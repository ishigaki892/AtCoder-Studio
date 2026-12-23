// bits/stdc++.h の、プリコンパイル済みヘッダー（D-299）
//
// C++（kp を変換したものも）のコンパイルの時間の多くは、bits/stdc++.h を毎回読む時間なので、前もって処理したものを
// アプリのフォルダの pch/ に置いて使い回す。
// - pch/<種類>/bits/ に、本物を読むだけの stdc++.h と、処理したもの（stdc++.h.gch）を置き、-I で最初に渡す。
//   GCC は .gch が使えない（前に別の #include や #define があるなど）と分かれば、横の stdc++.h から本物を読む
// - コンパイラ・SDK・オプションのどれかが変わったら作り直す（pch/<種類>/key に、作ったときのものを書いておく）
// - 作るのは裏で行う。できるまでと、作れないときは、使わずにコンパイルする（結果は同じ）

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

// アプリのフォルダの中の置き場所
pub const DIR: &str = "pch";

// オプションが違うと使えないので、種類ごとに作る
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    // 提出用と同じオプション
    Release,
    // kp のサンプルテストに続けて行う検査（最適化なし。D-295・D-300）
    Checked,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Release => "release",
            Kind::Checked => "checked",
        }
    }
}

// 作っている途中のものと、作れなかったもの（起動している間は、同じものを作り直さない）
static TRIED: Mutex<Option<HashSet<(PathBuf, String)>>> = Mutex::new(None);

// 使えるなら、-I に渡すフォルダ。まだなければ、裏で作り始めて None を返す。
// root は pch/ の場所、args は -I を除いたコンパイルのオプション
pub fn include_dir(root: &Path, kind: Kind, compiler: &Path, args: &[String]) -> Option<PathBuf> {
    let dir = root.join(kind.name());
    let key = key(compiler, args)?;
    if ready(&dir, &key) {
        return Some(dir);
    }
    let first = TRIED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get_or_insert_default()
        .insert((dir.clone(), key.clone()));
    if first {
        let (compiler, args) = (compiler.to_path_buf(), args.to_vec());
        std::thread::spawn(move || {
            let _ = create(&dir, &key, &compiler, &args);
        });
    }
    None
}

fn header(dir: &Path) -> PathBuf {
    dir.join("bits/stdc++.h")
}

fn compiled(dir: &Path) -> PathBuf {
    dir.join("bits/stdc++.h.gch")
}

fn ready(dir: &Path, key: &str) -> bool {
    std::fs::read_to_string(dir.join("key")).is_ok_and(|made| made == key)
        && compiled(dir).is_file()
}

// 何で作ったか：コンパイラの本体（リンクの先。Homebrew では版の入ったパス）、SDK、オプション
fn key(compiler: &Path, args: &[String]) -> Option<String> {
    let stamp = |path: &Path| -> Option<String> {
        let path = path.canonicalize().ok()?;
        let data = std::fs::metadata(&path).ok()?;
        let modified = data.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
        Some(format!(
            "{} {} {}",
            path.display(),
            data.len(),
            modified.as_millis()
        ))
    };
    let mut lines = vec![stamp(compiler)?];
    if let Some(sdk) = args
        .iter()
        .position(|arg| arg == "-isysroot")
        .and_then(|at| args.get(at + 1))
    {
        // SDK の版が書いてあるファイル。同じ場所のまま中身が入れ替わったのも分かる
        lines.push(stamp(&Path::new(sdk).join("SDKSettings.json")).unwrap_or_default());
    }
    lines.extend(args.iter().cloned());
    Some(lines.join("\n"))
}

// 作って置き換える。途中のものを使わないように、key を消してから入れ替え、最後に key を書く
fn create(dir: &Path, key: &str, compiler: &Path, args: &[String]) -> std::io::Result<()> {
    std::fs::create_dir_all(dir.join("bits"))?;
    std::fs::write(header(dir), "#include_next <bits/stdc++.h>\n")?;
    let making = dir.join("making");
    let mut command = Command::new(compiler);
    command
        .args(args)
        .args(["-x", "c++-header"])
        .arg(header(dir))
        .arg("-o")
        .arg(&making)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    crate::toolchain::clear_ide_env(&mut command);
    let status = command.status();
    if !status.as_ref().is_ok_and(|status| status.success()) {
        let _ = std::fs::remove_file(&making);
        status?;
        return Err(std::io::Error::other("g++ が失敗しました"));
    }
    let _ = std::fs::remove_file(dir.join("key"));
    std::fs::rename(&making, compiled(dir))?;
    std::fs::write(dir.join("key"), key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cpp::{self, CppSettings};

    // 実物の g++ で作り、別のフォルダのソースから使えること・使えないときも通ること・作り直しの条件を確かめる
    #[test]
    fn makes_and_uses_the_header_with_local_gcc() {
        let settings = CppSettings::default();
        let Ok(compiler) = cpp::find_compiler(&settings) else {
            eprintln!("g++ が見つからないので飛ばします");
            return;
        };
        let temp = std::env::temp_dir().join(format!("atcoder-studio-pch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp);
        std::fs::create_dir_all(temp.join("work")).unwrap();
        let root = temp.canonicalize().unwrap();
        let work = root.join("work");
        std::fs::write(
            work.join("a.cpp"),
            "#include <bits/stdc++.h>\nint main() { std::vector<int> v{3, 1}; std::sort(v.begin(), v.end()); return v[0]; }\n",
        )
        .unwrap();
        // 前に #define があると、.gch は使えない
        std::fs::write(
            work.join("b.cpp"),
            "#define _GLIBCXX_ASSERTIONS\n#include <bits/stdc++.h>\nint main() { return std::max(0, 1); }\n",
        )
        .unwrap();
        std::thread::scope(|scope| {
            for kind in [Kind::Release, Kind::Checked] {
                let (root, work, compiler) = (&root, &work, &compiler);
                scope.spawn(move || {
                    let args = cpp::shared_args(kind);
                    let dir = root.join(kind.name());
                    let key = key(compiler, &args).unwrap();
                    assert!(!ready(&dir, &key));
                    create(&dir, &key, compiler, &args).unwrap();
                    assert_eq!(include_dir(root, kind, compiler, &args), Some(dir.clone()));
                    // オプションが変わったら使わない
                    assert!(!ready(&dir, &format!("{key}\n-O3")));
                    for (source, used) in [("a.cpp", true), ("b.cpp", false)] {
                        let program = work.join(format!("{}-{source}.out", kind.name()));
                        let output = Command::new(compiler)
                            .current_dir(work)
                            .args(&args)
                            .arg(format!("-I{}", dir.display()))
                            .args(["-H", source, "-o"])
                            .arg(&program)
                            .output()
                            .unwrap();
                        let stderr = String::from_utf8_lossy(&output.stderr);
                        assert!(output.status.success(), "{stderr}");
                        // -H は、使った .gch の行を「!」で始める
                        assert_eq!(
                            stderr
                                .lines()
                                .any(|line| line.starts_with('!') && line.ends_with(".gch")),
                            used,
                            "{kind:?} {source}"
                        );
                        assert_eq!(Command::new(&program).status().unwrap().code(), Some(1));
                    }
                });
            }
        });
        let _ = std::fs::remove_dir_all(&root);
    }

    // 作れないときは、使わない（途中のファイルも残さない）
    #[test]
    fn leaves_nothing_usable_when_it_fails() {
        let root =
            std::env::temp_dir().join(format!("atcoder-studio-pch-fail-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("release");
        assert!(create(&dir, "key", Path::new("/usr/bin/false"), &[]).is_err());
        assert!(!ready(&dir, "key"));
        assert!(!dir.join("making").exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
