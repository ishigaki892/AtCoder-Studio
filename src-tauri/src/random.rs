// ランダムテスト（Phase 4b 作業 2。D-138・D-143）：生成器・愚直解・解答を繰り返し動かし、解答が愚直解と合わなくなる入力を探す
//
// 手順：生成器（example）と愚直解（example）を探す → 解答と一緒にビルドする（D-089）→
// 各回で、生成器に seed を 1 つ目の引数で渡して入力を作り、愚直解の出力を期待出力として解答を判定する（サンプルテストと同じ判定。D-140・D-141）。
// 解答が AC でなかったら、そこで止めて、より小さい反例を探し（D-296）、いちばん小さい入力と期待出力をテストのフォルダに `random-N.in`・`.out` として保存する。
// 生成器・愚直解の失敗は、解答の失敗とは数えず、止める（保存しない）

use std::fs::{self, File};
use std::io::Write;
use std::os::fd::OwnedFd;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use tauri::ipc::Channel;

use crate::compare::{self, Mode, TestSettings};
use crate::language::LangSettings;
use crate::process::{self, Limits, OUTPUT_LIMIT, Outcome, RUN_TIME_LIMIT};
use crate::run::{
    CaseResult, Finish, LogKind, NOT_CHECKED, Program, RandomFailure, RunEvent, Shrunk, Verdict,
    info, millis, prepare, relative, send, shown, verdict_of,
};
use crate::toolchain::{self, Target};
use crate::workspace::{MAX_FILE_SIZE, case_key};

// 生成器と愚直解の example の名前を決める（D-143 の 1）。
// 自分のバイナリ用の `<bin>_gen`・`<bin>_naive` があればそれを使い、なければ、パッケージのバイナリが 1 つのときに限り `gen`・`naive`。
// 見つからないときは、置くべきファイルの名前を理由に返す
// extension は、案内に出すファイルの拡張子（rs・cpp。D-212）
pub(crate) fn pick_programs(
    extension: &str,
    bins: &[String],
    examples: &[String],
    bin: &str,
) -> Result<(String, String), String> {
    let pick = |suffix: &str| -> Option<String> {
        let own = format!("{bin}_{suffix}");
        if examples.contains(&own) {
            return Some(own);
        }
        (bins.len() == 1 && examples.iter().any(|name| name == suffix)).then(|| suffix.to_string())
    };
    let generator = pick("gen");
    let naive = pick("naive");
    match (generator, naive) {
        (Some(generator), Some(naive)) => Ok((generator, naive)),
        (generator, naive) => {
            let mut missing = Vec::new();
            if generator.is_none() {
                missing.push(format!("生成器：examples/{bin}_gen.{extension}"));
            }
            if naive.is_none() {
                missing.push(format!("愚直解：examples/{bin}_naive.{extension}"));
            }
            Err(format!(
                "ランダムテストには、生成器と愚直解（正解の出力を出す遅い・単純な解法）の example が要ります。{} を作ってください（バイナリが 1 つなら、examples/gen.{extension}・examples/naive.{extension} でも使えます）",
                missing.join("、")
            ))
        }
    }
}

// 標準入力に渡す入力。パイプに書く別のスレッドを立てる（一時ファイルを作らない）。
// 読まずに終わるプログラムでは、書き込みが途中で失敗するが、無視してよい
pub(crate) fn pipe_input(bytes: &[u8]) -> Result<File, String> {
    let (reader, mut writer) =
        std::io::pipe().map_err(|error| format!("入力を渡せません：{error}"))?;
    let data = bytes.to_vec();
    std::thread::spawn(move || {
        let _ = writer.write_all(&data);
    });
    Ok(File::from(OwnedFd::from(reader)))
}

pub(crate) fn command(executable: &Program, dir: &Path) -> Command {
    let mut command = executable.command();
    command.current_dir(dir);
    toolchain::clear_ide_env(&mut command);
    command
}

// 生成器・愚直解を 1 回動かした結果
pub(crate) enum Helper {
    Done(Vec<u8>),
    Stopped,
    Failed(String),
}

// 生成器（seed を引数で渡す）か愚直解（入力を標準入力で渡す）を、通常実行と同じ上限（D-096）で 1 回動かす。
// 0 で終わり、出力の全体を得られたときだけ成功。失敗の理由と標準エラーは実行ログに出す
fn run_helper(
    what: &str,
    executable: &Program,
    dir: &Path,
    seed: u64,
    input: Option<&[u8]>,
    cancel: &Arc<AtomicBool>,
    emit: &mut dyn FnMut(RunEvent),
) -> Helper {
    run_helper_with(
        what,
        executable,
        dir,
        seed,
        None,
        input,
        OUTPUT_LIMIT,
        cancel,
        emit,
    )
}

// run_helper に、生成器の 2 つ目の引数（計算量の大きさの割合。D-270）と、出力の上限を足したもの
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_helper_with(
    what: &str,
    executable: &Program,
    dir: &Path,
    seed: u64,
    scale: Option<&str>,
    input: Option<&[u8]>,
    output_limit: usize,
    cancel: &Arc<AtomicBool>,
    emit: &mut dyn FnMut(RunEvent),
) -> Helper {
    let mut program = command(executable, dir);
    let stdin = match input {
        Some(bytes) => match pipe_input(bytes) {
            Ok(file) => Some(file),
            Err(message) => return Helper::Failed(message),
        },
        None => {
            program.arg(seed.to_string());
            program.args(scale);
            None
        }
    };
    let result = process::run(
        program,
        stdin,
        &Limits {
            time: Some(RUN_TIME_LIMIT),
            output: output_limit,
            memory: None,
        },
        cancel,
        |_, _| {},
    );
    let result = match result {
        Ok(result) => result,
        Err(message) => return Helper::Failed(format!("{what}を起動できません：{message}")),
    };
    // 動かしている間に止める操作があれば、終わり方にかかわらず止めたことにする（止めた回は数えない）
    if cancel.load(Ordering::SeqCst) {
        return Helper::Stopped;
    }
    let reason = match result.outcome {
        Outcome::Stopped => return Helper::Stopped,
        Outcome::Exited(0) if !result.output_left_open => return Helper::Done(result.stdout),
        Outcome::Exited(0) => "出力の全体を得られませんでした".to_string(),
        Outcome::Exited(code) => format!("終了コード {code}"),
        Outcome::Signaled(signal) => format!("シグナル {signal}"),
        Outcome::TimedOut => format!("{} 秒の上限を超えました", RUN_TIME_LIMIT.as_secs()),
        Outcome::OutputLimit(_) => format!(
            "出力が上限（{} MiB）を超えました",
            output_limit / 1024 / 1024
        ),
    };
    let stderr = shown(&result.stderr);
    if !stderr.is_empty() {
        emit(RunEvent::Log {
            kind: LogKind::Stderr,
            text: format!("[{what}の標準エラー]\n{stderr}\n"),
        });
    }
    Helper::Failed(format!("{what}が失敗しました（seed {seed}）：{reason}"))
}

// 保存の結果
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Saved {
    pub name: String,
    // 同じ入力がすでにあったので、新しくは書かなかった
    pub existing: bool,
}

// folder（またはその親のうち、いちばん近い今ある場所）が root の中か。リンクで外へ出ていないことを確かめる
fn ensure_inside(root: &Path, folder: &Path) -> Result<(), String> {
    let mut nearest = folder;
    while !nearest.exists() {
        nearest = nearest
            .parent()
            .ok_or_else(|| "テストのフォルダの場所を確かめられません".to_string())?;
    }
    let real = nearest
        .canonicalize()
        .map_err(|error| format!("テストのフォルダの場所を確かめられません：{error}"))?;
    if real.starts_with(root) {
        Ok(())
    } else {
        Err("テストのフォルダが作業領域の外にあるので保存できません".to_string())
    }
}

// 失敗したケースを、テストのフォルダに `random-N.in`・`random-N.out` として保存する（D-143 の 5）。
// 同じ入力の `random-*.in` がすでにあれば書かない。N は今ある最大の番号 + 1。既存のファイルは上書きしない
// （`create_new`。`.out` を先に作り、`.in` で完成させる）。
// 限界：確かめてから書くまでの間に、フォルダが差し替えられる場合（TOCTOU）は防げない
pub(crate) fn save_case(
    root: &Path,
    folder: &Path,
    input: &[u8],
    expected: &[u8],
) -> Result<Saved, String> {
    if input.len() as u64 > MAX_FILE_SIZE || expected.len() as u64 > MAX_FILE_SIZE {
        return Err("入力か期待出力が 1 MB を超えるので保存できません".to_string());
    }
    ensure_inside(root, folder)?;
    fs::create_dir_all(folder).map_err(|error| format!("テストのフォルダを作れません：{error}"))?;
    ensure_inside(root, folder)?;
    let mut max_number = 0;
    let entries =
        fs::read_dir(folder).map_err(|error| format!("テストのフォルダを読めません：{error}"))?;
    for entry in entries.flatten() {
        let file_name = entry.file_name().to_string_lossy().into_owned();
        let Some((stem, extension)) = file_name.rsplit_once('.') else {
            continue;
        };
        let Some((2, number)) = case_key(stem) else {
            continue;
        };
        if extension == "in" {
            let same = entry
                .metadata()
                .is_ok_and(|meta| meta.is_file() && meta.len() == input.len() as u64)
                && fs::read(entry.path()).is_ok_and(|bytes| bytes == input);
            if same {
                return Ok(Saved {
                    name: stem.to_string(),
                    existing: true,
                });
            }
        }
        if extension == "in" || extension == "out" {
            max_number = max_number.max(number);
        }
    }
    for number in max_number + 1..max_number + 6 {
        let name = format!("random-{number}");
        let create = |extension: &str, bytes: &[u8]| -> std::io::Result<()> {
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(folder.join(format!("{name}.{extension}")))?;
            file.write_all(bytes)
        };
        match create("out", expected) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(format!("{name}.out を保存できません：{error}")),
        }
        if let Err(error) = create("in", input) {
            let _ = fs::remove_file(folder.join(format!("{name}.out")));
            if error.kind() == std::io::ErrorKind::AlreadyExists {
                continue;
            }
            return Err(format!("{name}.in を保存できません：{error}"));
        }
        return Ok(Saved {
            name,
            existing: false,
        });
    }
    Err("保存する名前（random-N）を決められません".to_string())
}

fn verdict_code(verdict: &Verdict) -> &'static str {
    match verdict {
        Verdict::Accepted => "AC",
        Verdict::WrongAnswer => "WA",
        Verdict::Unjudged => "目視確認",
        Verdict::RuntimeError { .. } => "RE",
        Verdict::TimedOut => "TLE",
        Verdict::MemoryLimit => "MLE",
        Verdict::OutputLimit => "OLE",
        Verdict::OutputIncomplete => "出力を得られませんでした",
        Verdict::Interrupted => "中断",
        Verdict::NotRun => "未実行",
    }
}

// ランダムテストの 1 回分の材料
pub(crate) struct Plan<'a> {
    // パッケージのディレクトリ（プログラムの作業ディレクトリ）
    pub dir: &'a Path,
    // 作業領域のルート（canonicalize 済み。保存先の検査に使う）
    pub root: &'a Path,
    // 失敗したケースを保存するテストのフォルダ（まだなくてもよい）
    pub test_dir: &'a Path,
    pub solution: &'a Program,
    pub generator: &'a Program,
    pub naive: &'a Program,
    pub settings: &'a TestSettings,
    pub start_seed: u64,
    // 失敗を見つけたあと、より小さい反例を探す時間。0 なら探さない（D-296）
    pub shrink: Duration,
}

// より小さい反例を探す時間（D-296）
pub(crate) const SHRINK_LIMIT: Duration = Duration::from_secs(10);

// 1 つの入力で、愚直解と解答を動かした結果
struct Judged {
    seed: u64,
    input: Vec<u8>,
    expected: Vec<u8>,
    result: process::RunResult,
    verdict: Verdict,
}

enum Step {
    Done(Judged),
    Stopped,
    Failed(String),
}

// 愚直解の出力を期待出力として、解答を判定する。止めた回は、判定にかかわらず Stopped
fn judge(
    plan: &Plan,
    seed: u64,
    input: Vec<u8>,
    cancel: &Arc<AtomicBool>,
    emit: &mut dyn FnMut(RunEvent),
) -> Step {
    let expected = match run_helper(
        "愚直解",
        plan.naive,
        plan.dir,
        seed,
        Some(&input),
        cancel,
        emit,
    ) {
        Helper::Done(bytes) => bytes,
        Helper::Stopped => return Step::Stopped,
        Helper::Failed(message) => return Step::Failed(message),
    };
    let stdin = match pipe_input(&input) {
        Ok(file) => file,
        Err(message) => return Step::Failed(message),
    };
    let result = match process::run(
        command(plan.solution, plan.dir),
        Some(stdin),
        &Limits {
            time: Some(Duration::from_millis(plan.settings.time_limit_ms)),
            output: OUTPUT_LIMIT,
            // 実行中もメモリの制限を見て、超えたら止める（D-175）
            memory: Some(plan.settings.memory_limit_mib * 1024 * 1024),
        },
        cancel,
        |_, _| {},
    ) {
        Ok(result) => result,
        Err(message) => return Step::Failed(message),
    };
    let verdict = verdict_of(&result, Some(&expected), plan.settings);
    // 動かしている間に止める操作があれば、判定にかかわらず止める（止めた回は保存せず、数えない）
    if matches!(verdict, Verdict::Interrupted) || cancel.load(Ordering::SeqCst) {
        return Step::Stopped;
    }
    Step::Done(Judged {
        seed,
        input,
        expected,
        result,
        verdict,
    })
}

// ランダムテストの本体。events には、進み具合・実行ログ・失敗したケースを順に渡す
pub(crate) fn run_random(
    plan: &Plan,
    cancel: &Arc<AtomicBool>,
    emit: &mut dyn FnMut(RunEvent),
) -> Finish {
    let total = plan.settings.random_count as usize;
    let mut done = 0;
    let mut failure = None;
    let mut interrupted = false;
    let mut max_elapsed_ms: Option<u64> = None;
    for index in 0..total {
        if cancel.load(Ordering::SeqCst) {
            interrupted = true;
            break;
        }
        let seed = plan.start_seed + index as u64;
        emit(RunEvent::RandomProgress {
            index: index + 1,
            total,
            seed,
        });
        let input = match run_helper("生成器", plan.generator, plan.dir, seed, None, cancel, emit)
        {
            Helper::Done(bytes) => bytes,
            Helper::Stopped => {
                interrupted = true;
                break;
            }
            Helper::Failed(message) => return Finish::Failed { message },
        };
        let judged = match judge(plan, seed, input, cancel, emit) {
            Step::Done(judged) => judged,
            Step::Stopped => {
                interrupted = true;
                break;
            }
            Step::Failed(message) => return Finish::Failed { message },
        };
        done += 1;
        let elapsed_ms = millis(judged.result.elapsed);
        max_elapsed_ms = max_elapsed_ms.max(Some(elapsed_ms));
        emit(RunEvent::Log {
            kind: LogKind::Info,
            text: format!(
                "#{} seed {seed}：{}（{elapsed_ms} ms）\n",
                index + 1,
                verdict_code(&judged.verdict)
            ),
        });
        if matches!(judged.verdict, Verdict::Accepted) {
            continue;
        }
        let (judged, shrunk) = if plan.shrink.is_zero() {
            (judged, None)
        } else {
            let (judged, shrunk) = shrink(plan, judged, cancel, emit);
            (judged, Some(Box::new(shrunk)))
        };
        failure = Some(RandomFailure {
            seed,
            shrunk,
            ..report_failure(plan, judged, emit)
        });
        break;
    }
    Finish::RandomTested {
        total,
        done,
        start_seed: plan.start_seed,
        failure,
        interrupted,
        max_elapsed_ms,
    }
}

// 入力の大きさ：空白で区切った語の数、同じならバイト数で比べる（D-296）
fn input_size(input: &[u8]) -> (usize, usize) {
    let words = input
        .split(|byte| byte.is_ascii_whitespace())
        .filter(|word| !word.is_empty())
        .count();
    (words, input.len())
}

// より小さい反例を探す（D-296）。最初の失敗の次の seed から順に入力を作り、今の反例より小さいものだけを、愚直解・解答で
// 確かめる。同じ判定で失敗したら入れ替える。入力の値は直接変えない（生成器が守っている制約を壊さないため）。
// plan.shrink の時間がたつか、止める操作があるか、生成器・愚直解が失敗したら、そこまでの最小のものを返す
fn shrink(
    plan: &Plan,
    first: Judged,
    cancel: &Arc<AtomicBool>,
    emit: &mut dyn FnMut(RunEvent),
) -> (Judged, Shrunk) {
    let log = |emit: &mut dyn FnMut(RunEvent), text: String| {
        emit(RunEvent::Log {
            kind: LogKind::Info,
            text,
        })
    };
    let first_seed = first.seed;
    let first_words = input_size(&first.input).0;
    let code = verdict_code(&first.verdict);
    let mut best = first;
    let mut tried = 0;
    log(
        emit,
        format!(
            "\nより小さい反例を探しています（最大 {} 秒。「停止」で、そこまでの最小のものを使います）\n",
            plan.shrink.as_secs()
        ),
    );
    // 時間がたったときも、動いているプログラムをすぐに止められるように、止める印を別に持つ
    let halt = Arc::new(AtomicBool::new(false));
    let finished = AtomicBool::new(false);
    let started = Instant::now();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            while !finished.load(Ordering::SeqCst) {
                if cancel.load(Ordering::SeqCst) || started.elapsed() >= plan.shrink {
                    halt.store(true, Ordering::SeqCst);
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        let mut seed = first_seed;
        while !halt.load(Ordering::SeqCst) {
            let Some(next) = seed.checked_add(1) else {
                break;
            };
            seed = next;
            emit(RunEvent::RandomShrinking {
                seed,
                first_words,
                words: input_size(&best.input).0,
            });
            let step = match run_helper("生成器", plan.generator, plan.dir, seed, None, &halt, emit)
            {
                Helper::Done(input) => {
                    tried += 1;
                    if input_size(&input) >= input_size(&best.input) {
                        continue;
                    }
                    judge(plan, seed, input, &halt, emit)
                }
                Helper::Stopped => Step::Stopped,
                Helper::Failed(message) => Step::Failed(message),
            };
            match step {
                // 別の判定の失敗には入れ替えない（別の誤りかもしれないため）
                Step::Done(judged) if verdict_code(&judged.verdict) == code => {
                    log(
                        emit,
                        format!(
                            "seed {seed}：{code}（語の数 {} → {}）\n",
                            input_size(&best.input).0,
                            input_size(&judged.input).0
                        ),
                    );
                    best = judged;
                }
                Step::Done(_) => {}
                Step::Stopped => break,
                Step::Failed(message) => {
                    log(emit, format!("探すのをやめました：{message}\n"));
                    break;
                }
            }
        }
        finished.store(true, Ordering::SeqCst);
    });
    let words = input_size(&best.input).0;
    log(
        emit,
        if best.seed == first_seed {
            format!("{tried} 個の seed を試しましたが、より小さい反例は見つかりませんでした\n")
        } else {
            format!(
                "{tried} 個の seed を試し、より小さい反例を見つけました（seed {first_seed} → {}、語の数 {first_words} → {words}）\n",
                best.seed
            )
        },
    );
    let shrunk = Shrunk {
        seed: best.seed,
        first_words,
        words,
        tried,
    };
    (best, shrunk)
}

// 解答が AC でなかった回：保存して、サンプルテストのケースと同じ形で結果を送る
fn report_failure(plan: &Plan, judged: Judged, emit: &mut dyn FnMut(RunEvent)) -> RandomFailure {
    let Judged {
        seed,
        input,
        expected,
        result,
        verdict,
    } = judged;
    let code = verdict_code(&verdict);
    let saved = save_case(plan.root, plan.test_dir, &input, &expected);
    let (name, already_saved, blocked) = match &saved {
        Ok(saved) => (
            saved.name.clone(),
            saved.existing,
            "愚直解の出力を期待出力として保存しています".to_string(),
        ),
        Err(message) => (
            format!("seed-{seed}"),
            false,
            format!("保存できなかったケースです（{message}）"),
        ),
    };
    match &saved {
        Ok(saved) if saved.existing => emit(RunEvent::Log {
            kind: LogKind::Info,
            text: format!(
                "\n同じ入力が {}.in に保存されているので、新しくは保存しませんでした\n",
                saved.name
            ),
        }),
        Ok(saved) => emit(RunEvent::Log {
            kind: LogKind::Info,
            text: format!(
                "\nseed {seed} の入力と愚直解の出力を {}/{}.in・.out に保存しました\n",
                relative(plan.dir, plan.test_dir),
                saved.name
            ),
        }),
        Err(message) => emit(RunEvent::Log {
            kind: LogKind::Info,
            text: format!("\n失敗したケースを保存できませんでした：{message}\n"),
        }),
    }
    emit(RunEvent::Case {
        result: CaseResult {
            out_file: relative(plan.dir, &plan.test_dir.join(format!("{name}.out"))),
            name,
            verdict,
            elapsed_ms: Some(millis(result.elapsed)),
            input: shown(&input),
            input_truncated: input.len() > crate::run::DISPLAY_LIMIT,
            expected: Some(shown(&expected)),
            actual: shown(&result.stdout),
            stderr: shown(&result.stderr),
            save_blocked: Some(blocked),
            memory_kib: result.max_rss_bytes.map(|bytes| bytes.div_ceil(1024)),
            interaction: None,
            checked: false,
            runtime_error: None,
            inspection: None,
        },
    });
    RandomFailure {
        seed,
        verdict: code.to_string(),
        case: saved.ok().map(|saved| saved.name),
        already_saved,
        shrunk: None,
    }
}

// ランダムテストを、ビルドから始めて行う。dir はパッケージのディレクトリ、root は作業領域のルート
#[allow(clippy::too_many_arguments)]
pub(crate) fn random_target(
    dir: &Path,
    root: &Path,
    target: &Target,
    langs: &LangSettings,
    start_seed: u64,
    shrink: Duration,
    cancel: &Arc<AtomicBool>,
    channel: &Channel<RunEvent>,
) -> Finish {
    // 生成器・愚直解の名前、保存先、設定は、ビルドの前に確かめる（誤りならビルドしない）
    let extension = target.language.extension();
    let (prepared, (generator, naive, test_dir, settings)) = match prepare(
        dir,
        target,
        true,
        langs,
        cancel,
        channel,
        |bins, examples| {
            let tests = toolchain::test_dir(dir, bins, &target.bin);
            if let Some(notice) = &tests.notice {
                info(channel, format!("{notice}\n"));
            }
            let (generator, naive) = pick_programs(extension, bins, examples, &target.bin)
                .map_err(|message| Finish::Failed { message })?;
            let settings = tests
                .dir
                .as_deref()
                .map(compare::read_settings)
                .unwrap_or_else(|| Ok(TestSettings::default()))
                .map_err(|message| Finish::Failed { message })?;
            if matches!(settings.mode, Mode::None) {
                return Err(Finish::Failed {
                    message: "compare.json の mode が none のときは、ランダムテストできません（愚直解の出力と比べられません）".to_string(),
                });
            }
            let test_dir = tests.dir.unwrap_or_else(|| {
                if bins.len() == 1 {
                    dir.join("test")
                } else {
                    dir.join("test").join(&target.bin)
                }
            });
            let examples = vec![generator.clone(), naive.clone()];
            Ok(((generator, naive, test_dir, settings), examples))
        },
    ) {
        Ok(prepared) => prepared,
        Err(finish) => return finish,
    };
    let executable = prepared.executable.clone();
    let find = |name: &str, what: &str| prepared.example(name, what);
    let generator_exe = match find(&generator, "生成器") {
        Ok(path) => path,
        Err(finish) => return finish,
    };
    let naive_exe = match find(&naive, "愚直解") {
        Ok(path) => path,
        Err(finish) => return finish,
    };
    info(
        channel,
        format!(
            "\nランダムテスト：生成器 examples/{generator}.{extension}、愚直解 examples/{naive}.{extension}、最大 {} 回、開始の seed {}（生成器には seed を 1 つ目の引数で渡し、回ごとに 1 ずつ増やします）\n比較の方式：{}、時間の制限 {} ms、メモリの制限 {} MiB。失敗したケースの保存先：{}\n\n",
            settings.random_count,
            start_seed,
            mode_label(&settings.mode),
            settings.time_limit_ms,
            settings.memory_limit_mib,
            relative(dir, &test_dir)
        ),
    );
    let plan = Plan {
        dir,
        root,
        test_dir: &test_dir,
        solution: &executable,
        generator: &generator_exe,
        naive: &naive_exe,
        settings: &settings,
        start_seed,
        shrink,
    };
    let finish = run_random(&plan, cancel, &mut |event| send(channel, event));
    if let Finish::RandomTested {
        total,
        done,
        failure,
        interrupted,
        ..
    } = &finish
    {
        let text = if *interrupted {
            format!("\nランダムテストを止めました（{done} 回を判定済み）。{NOT_CHECKED}\n")
        } else if let Some(failure) = failure {
            format!(
                "\n{done} 回目（seed {}）で、解答が愚直解と合いませんでした。\n",
                failure.seed
            )
        } else {
            format!("\n{total} 回すべて、解答が愚直解と一致しました。\n")
        };
        info(channel, text);
    }
    finish
}

fn mode_label(mode: &Mode) -> &'static str {
    match mode {
        Mode::Whitespace => "空白緩和",
        Mode::Exact => "完全一致",
        Mode::Float { .. } => "浮動小数点",
        Mode::None => "比較しない",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    #[test]
    fn picks_generator_and_naive_by_name() {
        let one = names(&["solution"]);
        let two = names(&["a", "b"]);
        // バイナリが 1 つなら gen・naive でもよい
        assert_eq!(
            pick_programs("rs", &one, &names(&["gen", "naive"]), "solution"),
            Ok(("gen".to_string(), "naive".to_string()))
        );
        // 自分用の名前が先
        assert_eq!(
            pick_programs(
                "rs",
                &one,
                &names(&["gen", "naive", "solution_gen", "solution_naive"]),
                "solution"
            ),
            Ok(("solution_gen".to_string(), "solution_naive".to_string()))
        );
        // 片方ずつ決める
        assert_eq!(
            pick_programs("rs", &one, &names(&["solution_gen", "naive"]), "solution"),
            Ok(("solution_gen".to_string(), "naive".to_string()))
        );
        // バイナリが複数なら、gen・naive は使わない
        assert_eq!(
            pick_programs(
                "rs",
                &two,
                &names(&["a_gen", "a_naive", "gen", "naive"]),
                "a"
            ),
            Ok(("a_gen".to_string(), "a_naive".to_string()))
        );
        let error = pick_programs("rs", &two, &names(&["gen", "naive"]), "a").unwrap_err();
        assert!(error.contains("examples/a_gen.rs"), "{error}");
        assert!(error.contains("examples/a_naive.rs"), "{error}");
        // 足りないほうだけを知らせる
        let error = pick_programs("rs", &one, &names(&["gen"]), "solution").unwrap_err();
        assert!(error.contains("examples/solution_naive.rs"), "{error}");
        assert!(!error.contains("solution_gen.rs"), "{error}");
        // 似た名前は使わない
        assert!(
            pick_programs(
                "rs",
                &one,
                &names(&["gen2", "naive_x", "solution_gen_2"]),
                "solution"
            )
            .is_err()
        );
    }

    struct Dir(std::path::PathBuf);

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    // 作業領域のルート（canonicalize 済み）を作る。名前はテストごとに変える
    fn workspace(name: &str) -> Dir {
        let path = std::env::temp_dir().join(format!(
            "atcoder-studio-random-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Dir(path.canonicalize().unwrap())
    }

    #[test]
    fn saves_failed_cases_without_overwriting() {
        let ws = workspace("save");
        let folder = ws.0.join("pkg/test");
        // フォルダがなくても作って、random-1 から
        assert_eq!(
            save_case(&ws.0, &folder, b"5\n", b"10\n"),
            Ok(Saved {
                name: "random-1".to_string(),
                existing: false
            })
        );
        assert_eq!(fs::read(folder.join("random-1.in")).unwrap(), b"5\n");
        assert_eq!(fs::read(folder.join("random-1.out")).unwrap(), b"10\n");
        // 同じ入力は書かず、今の名前を返す
        assert_eq!(
            save_case(&ws.0, &folder, b"5\n", b"ignored\n"),
            Ok(Saved {
                name: "random-1".to_string(),
                existing: true
            })
        );
        assert_eq!(fs::read(folder.join("random-1.out")).unwrap(), b"10\n");
        // 違う入力は、最大の番号 + 1。番号が飛んでいても、sample-N や孤立した .out があっても上書きしない
        fs::write(folder.join("random-7.in"), "7\n").unwrap();
        fs::write(folder.join("random-9.out"), "orphan\n").unwrap();
        fs::write(folder.join("sample-20.in"), "x").unwrap();
        fs::write(folder.join("random-x.in"), "x").unwrap();
        assert_eq!(
            save_case(&ws.0, &folder, b"6\n", b"12\n"),
            Ok(Saved {
                name: "random-10".to_string(),
                existing: false
            })
        );
        assert_eq!(fs::read(folder.join("random-9.out")).unwrap(), b"orphan\n");
        // 1 MB を超える入力・期待出力は保存しない
        let big = vec![b'a'; MAX_FILE_SIZE as usize + 1];
        assert!(save_case(&ws.0, &folder, &big, b"1").is_err());
        assert!(save_case(&ws.0, &folder, b"1", &big).is_err());
        assert!(!folder.join("random-11.in").exists());
    }

    #[test]
    fn does_not_save_outside_the_workspace() {
        let ws = workspace("outside");
        let outside = workspace("outside-target");
        fs::create_dir_all(ws.0.join("pkg")).unwrap();
        // test がリンクで作業領域の外を指している
        std::os::unix::fs::symlink(&outside.0, ws.0.join("pkg/test")).unwrap();
        let error = save_case(&ws.0, &ws.0.join("pkg/test"), b"1", b"2").unwrap_err();
        assert!(error.contains("作業領域の外"), "{error}");
        // まだないフォルダでも、親がリンクで外を指していれば保存しない
        let error = save_case(&ws.0, &ws.0.join("pkg/test/inner"), b"1", b"2").unwrap_err();
        assert!(error.contains("作業領域の外"), "{error}");
        assert_eq!(fs::read_dir(&outside.0).unwrap().count(), 0);
        // 作業領域の外のフォルダを直接渡しても保存しない
        assert!(save_case(&ws.0, &outside.0, b"1", b"2").is_err());
        assert_eq!(fs::read_dir(&outside.0).unwrap().count(), 0);
    }

    // ---- 実際に cargo でビルドして動かす確認 ----

    use std::sync::Mutex;
    use tauri::ipc::InvokeResponseBody;

    // 送られたイベントを JSON のまま集めるチャンネル。on_event には、各イベントのあとに呼ぶ処理を渡せる
    fn collecting_channel(
        on_event: impl Fn(&serde_json::Value) + Send + Sync + 'static,
    ) -> (Channel<RunEvent>, Arc<Mutex<Vec<serde_json::Value>>>) {
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = events.clone();
        let channel = Channel::new(move |body| {
            if let InvokeResponseBody::Json(text) = body {
                let value: serde_json::Value = serde_json::from_str(&text).unwrap();
                on_event(&value);
                sink.lock().unwrap().push(value);
            }
            Ok(())
        });
        (channel, events)
    }

    fn logs(events: &Arc<Mutex<Vec<serde_json::Value>>>) -> String {
        events
            .lock()
            .unwrap()
            .iter()
            .filter(|event| event["type"] == "log")
            .map(|event| event["text"].as_str().unwrap().to_string())
            .collect()
    }

    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    // 解答は seed を n として、n % 7 == 3 なら間違った値、n % 11 == 5 なら 2 秒待ち（TLE）、n % 13 == 4 なら panic（RE）。
    // 愚直解は n == 2001 のとき panic。生成器は seed % 1000 == 999 のとき panic
    const SOLUTION: &str = r#"
use std::io::Read;
fn main() {
    let mut s = String::new();
    std::io::stdin().read_to_string(&mut s).unwrap();
    let n: i64 = s.trim().parse().unwrap();
    if n % 11 == 5 { std::thread::sleep(std::time::Duration::from_secs(2)); }
    if n % 13 == 4 { panic!("solution panic"); }
    println!("{}", if n % 7 == 3 { n * 2 + 1 } else { n * 2 });
}
"#;
    const NAIVE: &str = r#"
use std::io::Read;
fn main() {
    let mut s = String::new();
    std::io::stdin().read_to_string(&mut s).unwrap();
    let n: i64 = s.trim().parse().unwrap();
    if n == 2001 { panic!("naive panic"); }
    println!("{}", n * 2);
}
"#;
    const GENERATOR: &str = r#"
fn main() {
    let seed: u64 = std::env::args().nth(1).unwrap().parse().unwrap();
    if seed % 1000 == 999 { panic!("generator panic"); }
    println!("{seed}");
}
"#;

    struct Outcome2 {
        finish: Finish,
        events: Arc<Mutex<Vec<serde_json::Value>>>,
    }

    fn run_scenario(
        pkg: &Path,
        root: &Path,
        start_seed: u64,
        cancel: &Arc<AtomicBool>,
        channel: &Channel<RunEvent>,
        events: Arc<Mutex<Vec<serde_json::Value>>>,
    ) -> Outcome2 {
        let target = Target {
            package: "pkg".to_string(),
            bin: "solution".to_string(),
            language: crate::language::Language::Rust,
        };
        let finish = random_target(
            pkg,
            root,
            &target,
            &LangSettings::default(),
            start_seed,
            Duration::ZERO,
            cancel,
            channel,
        );
        Outcome2 { finish, events }
    }

    // ビルドから保存・停止まで、実際のプログラムで確かめる。cargo が要る（cargo build はネットワークを使わない）
    #[test]
    fn finds_differences_with_real_programs() {
        let ws = workspace("e2e");
        let pkg = ws.0.join("pkg");
        write(
            &pkg.join("Cargo.toml"),
            "[package]\nname = \"pkg\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[[bin]]\nname = \"solution\"\npath = \"src/solution.rs\"\n",
        );
        write(&pkg.join("src/solution.rs"), SOLUTION);
        write(&pkg.join("examples/gen.rs"), GENERATOR);
        write(&pkg.join("examples/naive.rs"), NAIVE);
        let test_dir = pkg.join("test");
        let fresh = || {
            let _ = fs::remove_dir_all(&test_dir);
        };
        let cancel = Arc::new(AtomicBool::new(false));

        // 1. 違いを見つける：seed 101（101 % 7 == 3）で WA。2 回目で止まり、random-1 に保存する
        fresh();
        let (channel, events) = collecting_channel(|_| {});
        let outcome = run_scenario(&pkg, &ws.0, 100, &cancel, &channel, events);
        let Finish::RandomTested {
            total,
            done,
            start_seed,
            failure: Some(failure),
            interrupted: false,
            ..
        } = &outcome.finish
        else {
            panic!("{:?}\n{}", outcome.finish, logs(&outcome.events));
        };
        assert_eq!((*total, *done, *start_seed), (100, 2, 100));
        assert_eq!(failure.seed, 101);
        assert_eq!(failure.verdict, "WA");
        assert_eq!(failure.case.as_deref(), Some("random-1"));
        assert!(!failure.already_saved);
        assert_eq!(fs::read(test_dir.join("random-1.in")).unwrap(), b"101\n");
        assert_eq!(fs::read(test_dir.join("random-1.out")).unwrap(), b"202\n");
        {
            let events = outcome.events.lock().unwrap();
            let progress: Vec<(u64, u64)> = events
                .iter()
                .filter(|event| event["type"] == "randomProgress")
                .map(|event| {
                    (
                        event["index"].as_u64().unwrap(),
                        event["seed"].as_u64().unwrap(),
                    )
                })
                .collect();
            assert_eq!(progress, vec![(1, 100), (2, 101)]);
            let case = events.iter().find(|event| event["type"] == "case").unwrap();
            assert_eq!(case["result"]["name"], "random-1");
            assert_eq!(case["result"]["verdict"]["kind"], "wrongAnswer");
            assert_eq!(case["result"]["input"], "101\n");
            assert_eq!(case["result"]["expected"], "202\n");
            assert_eq!(case["result"]["actual"], "203\n");
            assert_eq!(case["result"]["outFile"], "test/random-1.out");
            assert!(case["result"]["saveBlocked"].is_string());
        }
        let text = logs(&outcome.events);
        assert!(text.contains("seed 100：AC"), "{text}");
        assert!(text.contains("seed 101：WA"), "{text}");
        assert!(text.contains("開始の seed 100"), "{text}");

        // 2. 同じ失敗をもう一度見つけても、二重には保存しない
        let (channel, events) = collecting_channel(|_| {});
        let outcome = run_scenario(&pkg, &ws.0, 100, &cancel, &channel, events);
        let Finish::RandomTested {
            failure: Some(failure),
            ..
        } = &outcome.finish
        else {
            panic!("{:?}", outcome.finish);
        };
        assert_eq!(failure.case.as_deref(), Some("random-1"));
        assert!(failure.already_saved);
        assert!(!test_dir.join("random-2.in").exists());

        // 3. すべて一致：compare.json で回数を 3 に。何も保存しない（seed 105〜107 は、7・11・13 で割った余りが失敗の条件に当たらない）
        fresh();
        write(&test_dir.join("compare.json"), r#"{"randomCount": 3}"#);
        let (channel, events) = collecting_channel(|_| {});
        let outcome = run_scenario(&pkg, &ws.0, 105, &cancel, &channel, events);
        let Finish::RandomTested {
            total,
            done,
            failure: None,
            interrupted: false,
            max_elapsed_ms: Some(_),
            ..
        } = &outcome.finish
        else {
            panic!("{:?}\n{}", outcome.finish, logs(&outcome.events));
        };
        assert_eq!((*total, *done), (3, 3));
        assert!(!test_dir.join("random-1.in").exists());
        assert!(logs(&outcome.events).contains("3 回すべて"));

        // 4. TLE（seed 5 は 11 で割って 5。時間の制限 1000 ms）と RE（seed 4 は 13 で割って 4）
        fresh();
        write(
            &test_dir.join("compare.json"),
            r#"{"timeLimitMs": 1000, "randomCount": 5}"#,
        );
        let (channel, events) = collecting_channel(|_| {});
        let outcome = run_scenario(&pkg, &ws.0, 5, &cancel, &channel, events);
        let Finish::RandomTested {
            done: 1,
            failure: Some(failure),
            ..
        } = &outcome.finish
        else {
            panic!("{:?}\n{}", outcome.finish, logs(&outcome.events));
        };
        assert_eq!(failure.case.as_deref(), Some("random-1"));
        assert_eq!(failure.verdict, "TLE");
        assert_eq!(fs::read(test_dir.join("random-1.out")).unwrap(), b"10\n");
        {
            // 2 秒待つ解答を、制限（1000 ms）で止めている
            let events = outcome.events.lock().unwrap();
            let case = events.iter().find(|event| event["type"] == "case").unwrap();
            assert_eq!(case["result"]["verdict"]["kind"], "timedOut");
            assert!(case["result"]["elapsedMs"].as_u64().unwrap() < 1800);
        }
        let (channel, events) = collecting_channel(|_| {});
        let outcome = run_scenario(&pkg, &ws.0, 4, &cancel, &channel, events);
        assert!(matches!(
            &outcome.finish,
            Finish::RandomTested { failure: Some(failure), .. } if failure.verdict == "RE"
        ));
        let events = outcome.events.lock().unwrap();
        let case = events.iter().find(|event| event["type"] == "case").unwrap();
        assert_eq!(case["result"]["verdict"]["kind"], "runtimeError");
        assert_eq!(case["result"]["verdict"]["outcome"]["code"], 101);
        assert!(
            case["result"]["stderr"]
                .as_str()
                .unwrap()
                .contains("solution panic")
        );
        drop(events);
        assert!(test_dir.join("random-2.in").exists());

        // 5. 生成器が失敗：seed 999 で panic。解答の失敗とは数えず、保存しない
        fresh();
        let (channel, events) = collecting_channel(|_| {});
        let outcome = run_scenario(&pkg, &ws.0, 998, &cancel, &channel, events);
        let Finish::Failed { message } = &outcome.finish else {
            panic!("{:?}", outcome.finish);
        };
        assert!(
            message.contains("生成器が失敗しました（seed 999）"),
            "{message}"
        );
        assert!(logs(&outcome.events).contains("generator panic"));
        assert!(!test_dir.exists());

        // 6. 愚直解が失敗：seed 2001 で panic
        let (channel, events) = collecting_channel(|_| {});
        let outcome = run_scenario(&pkg, &ws.0, 2000, &cancel, &channel, events);
        let Finish::Failed { message } = &outcome.finish else {
            panic!("{:?}", outcome.finish);
        };
        assert!(
            message.contains("愚直解が失敗しました（seed 2001）"),
            "{message}"
        );
        assert!(!test_dir.exists());

        // 7. 停止：3 回目を始めたところで止める。止めた回は保存せず、数えない
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let (channel, events) = collecting_channel(move |event| {
            if event["type"] == "randomProgress" && event["index"] == 3 {
                flag.store(true, Ordering::SeqCst);
            }
        });
        let outcome = run_scenario(&pkg, &ws.0, 105, &stop, &channel, events);
        let Finish::RandomTested {
            done,
            failure: None,
            interrupted: true,
            ..
        } = &outcome.finish
        else {
            panic!("{:?}\n{}", outcome.finish, logs(&outcome.events));
        };
        assert!((2..=3).contains(done), "{done}");
        assert!(!test_dir.join("random-1.in").exists());
        assert!(logs(&outcome.events).contains("止めました"));

        // 8. 始める前の誤り：mode none、randomCount の範囲外、example がない（ビルドしない）
        write(&test_dir.join("compare.json"), r#"{"mode": "none"}"#);
        let (channel, events) = collecting_channel(|_| {});
        let outcome = run_scenario(&pkg, &ws.0, 100, &cancel, &channel, events);
        assert!(matches!(&outcome.finish, Finish::Failed { message } if message.contains("none")));
        write(&test_dir.join("compare.json"), r#"{"randomCount": 0}"#);
        let (channel, events) = collecting_channel(|_| {});
        let outcome = run_scenario(&pkg, &ws.0, 100, &cancel, &channel, events);
        assert!(
            matches!(&outcome.finish, Finish::Failed { message } if message.contains("randomCount"))
        );
        fs::remove_file(pkg.join("examples/naive.rs")).unwrap();
        fresh();
        let (channel, events) = collecting_channel(|_| {});
        let outcome = run_scenario(&pkg, &ws.0, 100, &cancel, &channel, events);
        assert!(
            matches!(&outcome.finish, Finish::Failed { message } if message.contains("examples/solution_naive.rs"))
        );

        // 9. 生成器にコンパイルエラー：CE。エラー一覧に場所が出る
        write(&pkg.join("examples/naive.rs"), NAIVE);
        write(
            &pkg.join("examples/gen.rs"),
            "fn main() { let x: i32 = \"a\"; }\n",
        );
        let (channel, events) = collecting_channel(|_| {});
        let outcome = run_scenario(&pkg, &ws.0, 100, &cancel, &channel, events);
        assert!(
            matches!(outcome.finish, Finish::CompileError),
            "{:?}",
            outcome.finish
        );
        let events = outcome.events.lock().unwrap();
        let diagnostics = events
            .iter()
            .find(|event| event["type"] == "diagnostics")
            .unwrap();
        assert_eq!(diagnostics["items"][0]["file"], "examples/gen.rs");
    }

    #[test]
    fn compares_inputs_by_words_then_bytes() {
        assert_eq!(input_size(b""), (0, 0));
        assert_eq!(input_size(b" 3\n1 2  3\n"), (4, 10));
        assert!(input_size(b"100000 5\n") < input_size(b"1 1 1\n"));
        assert!(input_size(b"1 5\n") < input_size(b"10 5\n"));
    }

    // より小さい反例を探す（D-296）。ビルドを待たないように、プログラムはシェルのスクリプトにする
    #[test]
    fn finds_smaller_failures() {
        let ws = workspace("shrink");
        let script = |name: &str, body: &str| {
            let path = ws.0.join(name);
            write(&path, &format!("#!/bin/sh\n{body}\n"));
            let mut permissions = fs::metadata(&path).unwrap().permissions();
            std::os::unix::fs::PermissionsExt::set_mode(&mut permissions, 0o755);
            fs::set_permissions(&path, permissions).unwrap();
            Program::native(path)
        };
        let naive = script("naive", "cat > /dev/null; echo ok");
        // 先頭が 9 なら WA、7 なら RE、ほかは AC
        let solution = script(
            "solution",
            "read a rest; case $a in 9) echo wrong;; 7) exit 3;; *) echo ok;; esac",
        );
        let settings = TestSettings::default();
        let test_dir = ws.0.join("test");
        let run = |generator: &Program, limit: Duration, stop_at: Option<u64>| {
            let _ = fs::remove_dir_all(&test_dir);
            let cancel = Arc::new(AtomicBool::new(false));
            let mut events = Vec::new();
            let finish = run_random(
                &Plan {
                    dir: &ws.0,
                    root: &ws.0,
                    test_dir: &test_dir,
                    solution: &solution,
                    generator,
                    naive: &naive,
                    settings: &settings,
                    start_seed: 1,
                    shrink: limit,
                },
                &cancel,
                &mut |event| {
                    let event = serde_json::to_value(&event).unwrap();
                    if event["type"] == "randomShrinking" && event["seed"].as_u64() == stop_at {
                        cancel.store(true, Ordering::SeqCst);
                    }
                    events.push(event);
                },
            );
            let Finish::RandomTested {
                done: 1,
                failure: Some(failure),
                interrupted: false,
                ..
            } = finish
            else {
                panic!("{finish:?}");
            };
            // 保存するのは 1 つだけ
            assert_eq!(failure.case.as_deref(), Some("random-1"));
            assert_eq!(fs::read_dir(&test_dir).unwrap().count(), 2);
            assert_eq!((failure.seed, failure.verdict.as_str()), (1, "WA"));
            let saved = fs::read_to_string(test_dir.join("random-1.in")).unwrap();
            (*failure.shrunk.unwrap(), saved, events)
        };
        // 2 は大きい、3 は小さいが RE、4 は小さい WA、5 は AC、6 はさらに小さい WA、7 は生成器の失敗
        let generator = script(
            "gen",
            "case $1 in 1) echo 9 a b c d;; 2) echo 9 a b c d e;; 3) echo 7 x;; 4) echo 9 a b;; 5) echo 8;; 6) echo 9 a;; *) exit 1;; esac",
        );
        let limit = Duration::from_secs(30);
        let (shrunk, saved, events) = run(&generator, limit, None);
        assert_eq!(saved, "9 a\n");
        assert_eq!(
            shrunk,
            Shrunk {
                seed: 6,
                first_words: 5,
                words: 2,
                tried: 5
            }
        );
        let words: Vec<_> = events
            .iter()
            .filter(|event| event["type"] == "randomShrinking")
            .map(|event| {
                (
                    event["firstWords"].as_u64().unwrap(),
                    event["words"].as_u64().unwrap(),
                )
            })
            .collect();
        assert_eq!(words, [(5, 5), (5, 5), (5, 5), (5, 3), (5, 3), (5, 2)]);
        // 画面に出すケースは、最小のものだけ
        let cases: Vec<_> = events
            .iter()
            .filter(|event| event["type"] == "case")
            .collect();
        assert_eq!(cases.len(), 1);
        assert_eq!(cases[0]["result"]["input"], "9 a\n");
        assert!(events.iter().any(|event| {
            event["text"]
                .as_str()
                .is_some_and(|text| text.contains("探すのをやめました"))
        }));

        // 「停止」：そこまでの最小のものを保存する
        let (shrunk, saved, _) = run(&generator, limit, Some(5));
        assert_eq!((shrunk.seed, saved.as_str()), (4, "9 a b\n"));

        // 時間の上限：動いている生成器も止め、最初の反例を保存する
        let slow = script("slow", "[ $1 = 1 ] || exec sleep 20; echo 9 a b c d");
        let started = Instant::now();
        let (shrunk, saved, _) = run(&slow, Duration::from_millis(300), None);
        assert!(started.elapsed() < Duration::from_secs(10));
        assert_eq!((shrunk.seed, shrunk.tried), (1, 0));
        assert_eq!(saved, "9 a b c d\n");
    }

    // C++ の生成器・愚直解・解答を g++-15 でビルドして試す（Phase 17 作業 7。D-212）。g++-15 が要る
    #[test]
    fn finds_differences_with_cpp_programs() {
        let cpp = LangSettings::default();
        if crate::cpp::find_compiler(&cpp.cpp).is_err() {
            eprintln!("g++-15 がないので飛ばします");
            return;
        }
        let ws = workspace("cpp");
        let pkg = ws.0.join("pkg");
        write(
            &pkg.join("main.cpp"),
            "#include <bits/stdc++.h>\nint main(){long long n;std::cin>>n;std::cout<<(n%7==3?n*2+1:n*2)<<std::endl;}\n",
        );
        write(
            &pkg.join("examples/naive.cpp"),
            "#include <bits/stdc++.h>\nint main(){long long n;std::cin>>n;std::cout<<n*2<<std::endl;}\n",
        );
        write(
            &pkg.join("examples/gen.cpp"),
            "#include <bits/stdc++.h>\nint main(int argc,char**argv){std::cout<<std::stoll(argv[1])<<std::endl;}\n",
        );
        let target = Target {
            package: "pkg".to_string(),
            bin: crate::cpp::BIN.to_string(),
            language: crate::language::Language::Cpp,
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let run = || {
            let (channel, events) = collecting_channel(|_| {});
            let finish = random_target(
                &pkg,
                &ws.0,
                &target,
                &cpp,
                100,
                Duration::ZERO,
                &cancel,
                &channel,
            );
            (finish, events)
        };

        // seed 101 で WA になり、random-1 に保存する。example は target/examples/ にビルドする
        let (finish, events) = run();
        let Finish::RandomTested {
            done,
            failure: Some(failure),
            ..
        } = &finish
        else {
            panic!("{finish:?}\n{}", logs(&events));
        };
        assert_eq!(*done, 2);
        assert_eq!((failure.seed, failure.verdict.as_str()), (101, "WA"));
        assert_eq!(failure.case.as_deref(), Some("random-1"));
        assert_eq!(fs::read(pkg.join("test/random-1.in")).unwrap(), b"101\n");
        assert_eq!(fs::read(pkg.join("test/random-1.out")).unwrap(), b"202\n");
        assert!(pkg.join("target/examples/gen").is_file());
        assert!(pkg.join("target/examples/naive").is_file());
        let text = logs(&events);
        assert!(
            text.contains("生成器 examples/gen.cpp、愚直解 examples/naive.cpp"),
            "{text}"
        );

        // より小さい反例を探す（D-296）：余分な語が減っていき、次に合わない 108、さらに 115 に入れ替わる
        let _ = fs::remove_dir_all(pkg.join("test"));
        write(
            &pkg.join("examples/gen.cpp"),
            "#include <bits/stdc++.h>\nint main(int,char**argv){long long n=std::stoll(argv[1]);std::cout<<n;for(long long i=n;i<110;i++)std::cout<<\" 0\";std::cout<<std::endl;}\n",
        );
        let (channel, events) = collecting_channel(|_| {});
        let limit = Duration::from_secs(4);
        let finish = random_target(&pkg, &ws.0, &target, &cpp, 100, limit, &cancel, &channel);
        let Finish::RandomTested {
            failure: Some(failure),
            ..
        } = &finish
        else {
            panic!("{finish:?}\n{}", logs(&events));
        };
        let shrunk = failure.shrunk.as_deref().unwrap();
        assert_eq!((failure.seed, shrunk.seed), (101, 115));
        assert_eq!((shrunk.first_words, shrunk.words), (10, 1));
        assert_eq!(fs::read(pkg.join("test/random-1.in")).unwrap(), b"115\n");
        assert_eq!(fs::read(pkg.join("test/random-1.out")).unwrap(), b"230\n");
        println!("4 秒で試した seed：{}", shrunk.tried);

        // 愚直解がない：C++ の名前で案内し、ビルドしない
        fs::remove_file(pkg.join("examples/naive.cpp")).unwrap();
        let (finish, _) = run();
        assert!(
            matches!(&finish, Finish::Failed { message } if message.contains("examples/main_naive.cpp") && message.contains("examples/naive.cpp")),
            "{finish:?}"
        );

        // 生成器にコンパイルエラー：CE。エラー一覧に、生成器のファイルの場所が出る
        write(
            &pkg.join("examples/naive.cpp"),
            "#include <bits/stdc++.h>\nint main(){long long n;std::cin>>n;std::cout<<n*2<<std::endl;}\n",
        );
        write(
            &pkg.join("examples/gen.cpp"),
            "int main() { int x = \"a\"; }\n",
        );
        let (finish, events) = run();
        assert!(matches!(finish, Finish::CompileError), "{finish:?}");
        let events = events.lock().unwrap();
        let diagnostics = events
            .iter()
            .rfind(|event| event["type"] == "diagnostics")
            .unwrap();
        assert_eq!(diagnostics["items"][0]["file"], "examples/gen.cpp");
        assert_eq!(diagnostics["items"][0]["line"], 1);
    }

    // Python の生成器・愚直解・解答で試す（Phase 19 作業 1。D-220〜D-222）。手元にジャッジと同じ CPython 3.13 がないので、
    // 版だけを「Python 3.13.7」と答え、ほかは Homebrew の python3 に渡す代わりの処理系で動かす（版の確かめ・構文の確かめ・
    // 命令の組み立て・example の名前を確かめる。Python の版の違いによる動きの違いは確かめない）
    #[test]
    fn finds_differences_with_python_programs() {
        let real = Path::new("/opt/homebrew/bin/python3");
        if !real.is_file() {
            eprintln!("/opt/homebrew/bin/python3 がないので飛ばします");
            return;
        }
        let ws = workspace("python");
        let stand_in = ws.0.join("bin/python3.13");
        write(
            &stand_in,
            &format!(
                "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then echo \"Python 3.13.7\"; exit 0; fi\nexec {} \"$@\"\n",
                real.display()
            ),
        );
        let mut permissions = fs::metadata(&stand_in).unwrap().permissions();
        std::os::unix::fs::PermissionsExt::set_mode(&mut permissions, 0o755);
        fs::set_permissions(&stand_in, permissions).unwrap();
        let mut langs = LangSettings::default();
        langs.python.cpython = stand_in.to_string_lossy().into_owned();
        let pkg = ws.0.join("pkg");
        write(
            &pkg.join("main.py"),
            "n = int(input())\nprint(n * 2 + 1 if n % 7 == 3 else n * 2)\n",
        );
        write(
            &pkg.join("examples/naive.py"),
            "n = int(input())\nprint(n * 2)\n",
        );
        write(
            &pkg.join("examples/gen.py"),
            "import sys\nprint(int(sys.argv[1]))\n",
        );
        let target = Target {
            package: "pkg".to_string(),
            bin: crate::python::BIN.to_string(),
            language: crate::language::Language::Python,
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let run = |langs: &LangSettings| {
            let (channel, events) = collecting_channel(|_| {});
            let finish = random_target(
                &pkg,
                &ws.0,
                &target,
                langs,
                100,
                Duration::ZERO,
                &cancel,
                &channel,
            );
            (finish, events)
        };

        // seed 101 で WA になり、random-1 に保存する
        let (finish, events) = run(&langs);
        let Finish::RandomTested {
            done,
            failure: Some(failure),
            ..
        } = &finish
        else {
            panic!("{finish:?}\n{}", logs(&events));
        };
        assert_eq!(*done, 2);
        assert_eq!((failure.seed, failure.verdict.as_str()), (101, "WA"));
        assert_eq!(fs::read(pkg.join("test/random-1.out")).unwrap(), b"202\n");
        let text = logs(&events);
        assert!(text.contains("ローカル：Python 3.13.7"), "{text}");
        assert!(
            text.contains("生成器 examples/gen.py、愚直解 examples/naive.py"),
            "{text}"
        );
        // __pycache__ を作らない（-B・compile だけの確かめ）
        assert!(!pkg.join("__pycache__").exists());
        assert!(!pkg.join("examples/__pycache__").exists());

        // 愚直解がない：Python の名前で案内する
        fs::rename(pkg.join("examples/naive.py"), pkg.join("naive.bak")).unwrap();
        let (finish, _) = run(&langs);
        assert!(
            matches!(&finish, Finish::Failed { message } if message.contains("examples/main_naive.py") && message.contains("examples/naive.py")),
            "{finish:?}"
        );
        fs::rename(pkg.join("naive.bak"), pkg.join("examples/naive.py")).unwrap();

        // 生成器に構文の誤り：CE。エラー一覧に、生成器のファイルの場所と行が出る
        write(
            &pkg.join("examples/gen.py"),
            "import sys\nif True\n    print(1)\n",
        );
        let (finish, events) = run(&langs);
        assert!(matches!(finish, Finish::CompileError), "{finish:?}");
        {
            let events = events.lock().unwrap();
            let diagnostics = events
                .iter()
                .rfind(|event| event["type"] == "diagnostics")
                .unwrap();
            assert_eq!(diagnostics["items"][0]["file"], "examples/gen.py");
            assert_eq!(diagnostics["items"][0]["line"], 2);
        }

        // ジャッジと違う版（Homebrew の python3 そのもの）は動かさない
        langs.python.cpython = real.to_string_lossy().into_owned();
        let (finish, _) = run(&langs);
        assert!(
            matches!(&finish, Finish::Failed { message } if message.contains("ジャッジの CPython") && message.contains("brew install python@3.13")),
            "{finish:?}"
        );
    }

    // kp：作ったフォルダの生成器・愚直解・入力のコードが、そのままランダムテストで動く（D-287）。
    // いろいろな入力の形で確かめる。kpc は KPC_TEST_KPC で渡したときだけ動かす
    #[test]
    fn runs_generated_kp_programs() {
        let Some(kpc) = std::env::var_os("KPC_TEST_KPC") else {
            eprintln!("KPC_TEST_KPC が無いので、kp のランダムテストのテストを飛ばす");
            return;
        };
        // 名前、入力の形式、制約、入力例、作られるはずの read
        type Shape = (
            &'static str,
            &'static [&'static str],
            &'static [&'static str],
            &'static str,
            &'static str,
        );
        let shapes: [Shape; 5] = [
            (
                "row",
                &["<var>N</var>\n<var>A_1</var> <var>\\ldots</var> <var>A_N</var>"],
                &[
                    "1 \\leq N \\leq 2\\times 10^5",
                    "-10^9 \\leq A_i \\leq 10^9",
                ],
                "2\n1 2\n",
                "read A: [int; N]",
            ),
            (
                "column",
                &[
                    "<var>N</var> <var>M</var>\n<var>A_1</var> <var>B_1</var>\n<var>\\vdots</var>\n<var>A_M</var> <var>B_M</var>",
                ],
                &[
                    "2 \\leq N \\leq 10",
                    "1 \\leq M \\leq 10",
                    "1 \\leq A_i \\lt B_i \\leq N",
                ],
                "3 2\n1 2\n2 3\n",
                "read A_B: [(int, int); M]",
            ),
            (
                "grid",
                &[
                    "<var>H</var> <var>W</var>\n<var>S_{1,1} S_{1,2} \\cdots S_{1,W}</var>\n<var>\\vdots</var>\n<var>S_{H,1} S_{H,2} \\cdots S_{H,W}</var>",
                ],
                &[
                    "1 \\leq H,W \\leq 10",
                    "<var>S_{i,j}</var> は <code>.</code> または <code>#</code> のいずれか",
                ],
                "2 3\n.#.\n##.\n",
                "read S: [str; H]",
            ),
            (
                "string",
                &["<var>S</var>\n<var>X</var>"],
                &[
                    "<var>S</var> は英小文字からなる文字列",
                    "0 \\leq X \\leq 1",
                    "<var>X</var> は実数である",
                ],
                "abc\n0.5\n",
                "read S: str",
            ),
            (
                "cases",
                &[
                    "<var>T</var>\n<var>\\text{case}_1</var>\n<var>\\vdots</var>\n<var>\\text{case}_T</var>",
                    "<var>N</var>\n<var>A_1</var> <var>\\ldots</var> <var>A_N</var>",
                ],
                &[
                    "1 \\leq T \\leq 10",
                    "1 \\leq N \\leq 10",
                    "1 \\leq A_i \\leq 10",
                ],
                "2\n1\n5\n3\n1 2 3\n",
                "read A: [int; N]",
            ),
        ];
        let mut langs = LangSettings::default();
        langs.kp.kpc = kpc.to_string_lossy().into_owned();
        // 時間を測るほかのテストの邪魔をしないように、同時に動かすのは 2 つまで
        std::thread::scope(|scope| {
            for group in shapes.chunks(3) {
                let langs = &langs;
                scope.spawn(move || {
        for (name, inputs, constraints, sample, read) in group {
            let ws = workspace(&format!("random-kp-{name}"));
            let list = |items: &[&str], tag: &str| {
                items
                    .iter()
                    .map(|item| format!("<{tag}>{item}</{tag}>"))
                    .collect::<String>()
            };
            let problem = crate::problem::Problem {
                title: "A".to_string(),
                time_limit: "2 sec".to_string(),
                memory_limit: "1024 MiB".to_string(),
                statement_html: format!(
                    "<section><h3>制約</h3><ul>{}</ul></section><section><h3>入力</h3>{}</section>",
                    list(constraints, "li"),
                    list(inputs, "pre")
                ),
                samples: vec![crate::problem::Sample {
                    input: sample.to_string(),
                    output: String::new(),
                }],
            };
            let mut template =
                crate::scaffold::load_template(&ws.0, crate::language::Language::Kp).unwrap();
            template.fill = Some(crate::scaffold::FillInput {
                main_loop: false,
                lowercase: false,
            });
            let root = ws.0.canonicalize().unwrap();
            let made = crate::scaffold::write_package(&root, &root, "pkg", &problem, &template);
            assert_eq!(made.error, None, "{name}");
            let pkg = root.join("pkg");
            // 入力を過不足なく読めたかを見るため、残りの語を出力にする
            let source = fs::read_to_string(pkg.join("main.kp")).unwrap();
            assert!(source.contains(read), "{name}\n{source}");
            // main の中で読むので、残りも main（複数のときは testcases の後の最上位）で読む
            let rest = "read rest: [str; *]\nprint(len(rest), rest)\n";
            let whole = match source.strip_suffix("    \n}\n") {
                Some(head) if source.contains("fn main() {") => {
                    format!("{head}    {}}}\n", rest.replacen('\n', "\n    ", 1))
                }
                _ => format!("{source}{rest}"),
            };
            for file in ["main.kp", "examples/naive.kp"] {
                write(&pkg.join(file), &whole);
            }
            write(
                &pkg.join("test/compare.json"),
                "{ \"mode\": \"exact\", \"randomCount\": 10, \"timeLimitMs\": 10000 }",
            );
            let target = Target {
                package: "pkg".to_string(),
                bin: crate::kp::BIN.to_string(),
                language: crate::language::Language::Kp,
            };
            let cancel = Arc::new(AtomicBool::new(false));
            let (channel, events) = collecting_channel(|_| {});
            let finish = random_target(&pkg, &root, &target, langs, 1, Duration::ZERO, &cancel, &channel);
            assert!(
                matches!(
                    finish,
                    Finish::RandomTested {
                        done: 10,
                        failure: None,
                        ..
                    }
                ),
                "{name} {finish:?}\n{source}\n{}",
                logs(&events)
            );
            // 作った入力を過不足なく読み切る。同じ seed なら同じ入力、違う seed なら違う入力がある
            let run = |program: &str, args: &[&str], input: &[u8]| {
                use std::io::Write;
                let mut child = std::process::Command::new(pkg.join(program))
                    .args(args)
                    .stdin(std::process::Stdio::piped())
                    .stdout(std::process::Stdio::piped())
                    .spawn()
                    .unwrap();
                let _ = child.stdin.take().unwrap().write_all(input);
                child.wait_with_output().unwrap().stdout
            };
            let mut seen = std::collections::HashSet::new();
            for seed in ["1", "2", "3", "4", "5"] {
                let input = run("target/examples/gen", &[seed], b"");
                assert_eq!(input, run("target/examples/gen", &[seed], b""), "{name}");
                // 末尾に足した印だけが残る（途中で読めなくなると、印も読めない）
                let marked = [&input[..], b"END\n"].concat();
                let rest = run("target/examples/naive", &[], &marked);
                assert_eq!(rest, b"1 END\n", "{name}\n{}", String::from_utf8_lossy(&input));
                seen.insert(input);
            }
            assert!(seen.len() > 1, "{name}");
        }
        });
            }
        });
    }
}
