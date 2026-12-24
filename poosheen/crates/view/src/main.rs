//! `view` opens a window, `view shot` writes a picture, `view bench` measures.

#[cfg(not(target_arch = "wasm32"))]
mod cli;
#[cfg(not(target_arch = "wasm32"))]
mod start;

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    if let Err(e) = cli::run(&std::env::args().skip(1).collect::<Vec<_>>()) {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

#[cfg(target_arch = "wasm32")]
fn main() {}
