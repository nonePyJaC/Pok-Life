#[cfg(any(windows, test))]
mod clock;
#[cfg(any(windows, test))]
mod content;
#[cfg(windows)]
mod desktop;
mod game;
#[cfg(windows)]
mod native;
#[cfg(test)]
mod regression;
#[cfg(any(windows, test))]
mod session;
mod sprite;
mod storage;
#[cfg(any(windows, test))]
mod theme;
mod travel;

fn main() {
    if let Err(e) = run() {
        eprintln!("PokéLife: {e}");
        #[cfg(windows)]
        if std::env::args_os().nth(1).is_none_or(|a| a == "--play") {
            native::error(&e.to_string());
        }
        std::process::exit(1);
    }
}

fn run() -> std::io::Result<()> {
    use std::{env, io, path::PathBuf};
    let mut args = env::args_os().skip(1);
    let mode = args.next().unwrap_or_else(|| "--play".into());
    let root = || -> io::Result<PathBuf> {
        env::var_os("POKELIFE_DATA_DIR")
            .or_else(|| {
                env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("PokeLife").into())
            })
            .map(PathBuf::from)
            .ok_or_else(|| io::Error::other("Set POKELIFE_DATA_DIR to the user data directory"))
    };
    let argument_path = |arg: Option<std::ffi::OsString>| {
        arg.map(PathBuf::from)
            .ok_or_else(|| io::Error::other("缺少路径参数"))
    };
    match mode.to_str() {
        Some("--check-assets") => {
            let path = argument_path(args.next())?;
            let assets = sprite::AnimationSet::load(&path)?;
            for pose in sprite::Pose::ALL {
                let (frames, directions) = assets.count(pose);
                let first = assets.frame(pose, directions - 1, 0);
                println!("{}: {frames} frames, {directions} directions, first: {}x{} at {:?}, {}ms",
                         pose.file(), first.width, first.height, first.anchor, first.millis);
                for scale in 2..=4 {
                    assert_eq!(first.draw(scale, false).len(), (first.width * first.height * 4 * scale * scale) as usize);
                }
            }
            Ok(())
        }
        Some("--backup") => {
            let to = argument_path(args.next())?;
            let store = storage::Store::open(&root()?)?;
            let (world, _) = store.load()?;
            store.export(&to, &world)
        }
        Some("--restore") => {
            let from = argument_path(args.next())?;
            let store = storage::Store::open(&root()?)?;
            store.restore(&from)?;
            Ok(())
        }
        #[cfg(windows)]
        Some("--static" | "--isolated" | "--preview" | "--interact" | "--actions") => desktop::run(),
        #[cfg(windows)]
        Some("--play") => native::run(&root()?, None),
        #[cfg(windows)]
        Some("--ui-preview") => native::preview(&argument_path(args.next())?),
        #[cfg(windows)]
        Some("--smoke-play") => {
            let mode = match args.next().as_deref().and_then(|a| a.to_str()) {
                None | Some("static") => native::Smoke::Static,
                Some("walk") => native::Smoke::Walk,
                Some("sleep") => native::Smoke::Sleep,
                Some("hidden") => native::Smoke::Hidden,
                _ => return Err(io::Error::other("use --smoke-play static|walk|sleep|hidden [seconds]")),
            };
            let seconds = args.next().and_then(|a| a.to_str()?.parse::<u64>().ok()).unwrap_or(10);
            native::run(&root()?.join("benchmark"), Some((mode, seconds.clamp(1, 86_400))))
        }
        _ => Err(io::Error::other("Windows: --play, --preview, --interact [X Y], --actions [2|3|4]; CLI: --check-assets DIR, --backup FILE, --restore FILE")),
    }
}
