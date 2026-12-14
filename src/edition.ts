// 通常版とローカル版（通信しない「AtCoder Studio for local」。D-280）の作り分け。
// ローカル版は vite の mode を offline にしてビルドする（src-tauri/tauri.local.conf.json の build が
// `npm run build:local`・`npm run dev:local` を呼ぶ）。Rust 側は cargo の feature online で分ける。
// ONLINE はビルドのときに決まる値なので、`ONLINE && …` の中の通信する部品は、ローカル版のファイルに入らない
export const ONLINE = import.meta.env.MODE !== "offline";
