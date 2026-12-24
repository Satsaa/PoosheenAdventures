//! `cargo run -p pa_web` builds the page into `target/web` and serves it. `-- build` only builds, `-- serve` only
//! serves; a port may follow, and `--open` lets other devices in the same network see it.

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    if let Err(e) = native::run(&std::env::args().skip(1).collect::<Vec<_>>()) {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::io::{BufRead as _, BufReader, Write as _};
    use std::net::{TcpListener, TcpStream};
    use std::path::{Path, PathBuf};
    use std::process::Command;

    const TARGET: &str = "wasm32-unknown-unknown";

    fn build(root: &Path, target: &Path, out: &Path) -> Result<(), String> {
        let done = Command::new(env!("CARGO"))
            .current_dir(root)
            .args([
                "build",
                "--release",
                "-p",
                "pa_web",
                "--lib",
                "--target",
                TARGET,
            ])
            .status()
            .map_err(|e| e.to_string())?;
        if !done.success() {
            return Err(format!(
                "the program did not build; is the target there? rustup target add {TARGET}"
            ));
        }
        let says = |e: std::io::Error| e.to_string();
        // All but the page itself lies in a folder that is named by what is in it. Under names that stay, a browser would
        // take some files from an earlier day and some from today, and those do not fit together.
        let new = target.join("web-new");
        for old in [&new, out] {
            if old.exists() {
                std::fs::remove_dir_all(old).map_err(says)?;
            }
        }
        std::fs::create_dir_all(&new).map_err(says)?;
        std::fs::create_dir_all(out).map_err(says)?;
        wasm_bindgen_cli_support::Bindgen::new()
            .input_path(target.join(TARGET).join("release/pa_web.wasm"))
            .omit_default_module_path(false)
            // Names of functions are for debuggers only, and were a sixth of the page.
            .remove_name_section(true)
            .remove_producers_section(true)
            .web(true)
            .and_then(|b| b.typescript(false).out_name("view").generate(&new))
            .map_err(|e| format!("{e:#}"))?;
        let page = root.join("crates/web/page");
        for file in std::fs::read_dir(&page).map_err(says)?.flatten() {
            if file.file_name() != "index.html" {
                std::fs::copy(file.path(), new.join(file.file_name())).map_err(says)?;
            }
        }
        let mut files: Vec<_> = std::fs::read_dir(&new).map_err(says)?.flatten().collect();
        files.sort_by_key(std::fs::DirEntry::file_name);
        let mut all = Vec::new();
        for f in files {
            all.extend(store::digest(f.file_name().as_encoded_bytes()).to_le_bytes());
            all.extend(store::digest(&std::fs::read(f.path()).map_err(says)?).to_le_bytes());
        }
        let folder = format!("v-{:016x}", store::digest(&all) as u64);
        std::fs::rename(&new, out.join(&folder)).map_err(says)?;
        let text = std::fs::read_to_string(page.join("index.html")).map_err(says)?;
        std::fs::write(out.join("index.html"), within(&text, &folder)).map_err(says)?;
        Ok(())
    }

    /// The page with its own files taken from a folder.
    fn within(text: &str, folder: &str) -> String {
        ["href", "src"].iter().fold(text.to_owned(), |t, what| {
            t.split(&format!("{what}=\""))
                .enumerate()
                .map(|(i, part)| {
                    let name = part.split('"').next().unwrap_or_default();
                    // Marks within the page and data have no file.
                    let file = i > 0 && (name.ends_with(".css") || name.ends_with(".js"));
                    match (i, file) {
                        (0, _) => part.to_owned(),
                        (_, true) => format!("{what}=\"{folder}/{part}"),
                        (_, false) => format!("{what}=\"{part}"),
                    }
                })
                .collect()
        })
    }

    fn answer(mut to: TcpStream, out: &Path) -> std::io::Result<()> {
        let mut lines = BufReader::new(to.try_clone()?).lines();
        let first = lines.next().transpose()?.unwrap_or_default();
        while lines.next().transpose()?.is_some_and(|l| !l.is_empty()) {}
        let path = first.split(' ').nth(1).unwrap_or("/");
        let name = path.split('?').next().unwrap_or("").trim_start_matches('/');
        let name = if name.is_empty() { "index.html" } else { name };
        // The page and one folder; nothing outside is ever asked for by the page itself.
        let plain = !name.contains('\\')
            && name.split('/').count() < 3
            && name
                .split('/')
                .all(|p| !p.is_empty() && !p.starts_with('.'));
        let kind = match name.rsplit('.').next() {
            Some("html") => "text/html; charset=utf-8",
            Some("js") => "text/javascript",
            Some("css") => "text/css",
            Some("wasm") => "application/wasm",
            Some("svg") => "image/svg+xml",
            _ => "application/octet-stream",
        };
        let body = plain.then(|| std::fs::read(out.join(name)).ok()).flatten();
        let (code, body) = body.map_or(("404 Not Found", Vec::new()), |b| ("200 OK", b));
        // In a sandboxed frame the page counts as nobody's, and may only have files that are open to all.
        write!(
            to,
            "HTTP/1.1 {code}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n",
            body.len()
        )?;
        to.write_all(&body)
    }

    fn serve(out: PathBuf, port: u16, open: bool) -> Result<(), String> {
        let host = if open { "0.0.0.0" } else { "127.0.0.1" };
        let listener = TcpListener::bind((host, port)).map_err(|e| format!("port {port}: {e}"))?;
        println!("http://{}:{port}", if open { host } else { "localhost" });
        for to in listener.incoming().flatten() {
            let out = out.clone();
            std::thread::spawn(move || {
                // A browser that hangs up early is no trouble of ours.
                let _ = answer(to, &out);
            });
        }
        Ok(())
    }

    pub fn run(args: &[String]) -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let target =
            std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), PathBuf::from);
        let out = target.join("web");
        let has = |w: &str| args.iter().any(|a| a == w);
        if !has("serve") {
            build(&root, &target, &out)?;
            println!("built into {}", out.display());
        }
        if has("build") {
            return Ok(());
        }
        let port = args.iter().find_map(|a| a.parse().ok()).unwrap_or(8080);
        serve(out, port, has("--open"))
    }

    #[test]
    fn only_files_move_into_the_folder() {
        let page =
            r##"<link href="data:,"><link href="a.css"><use href="#s"/><script src="b.js">"##;
        let moved =
            r##"<link href="data:,"><link href="v/a.css"><use href="#s"/><script src="v/b.js">"##;
        assert_eq!(within(page, "v"), moved);
    }
}
