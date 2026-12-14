// SDK 3b95f14d195a56e24cc12608d52b408398bd561a from
// https://github.com/elripalda/RecompAchievements, without RetroAchievements.
use std::path::Path;

fn main() {
    let root = Path::new("vendor/recomp-achievements");
    let rc = root.join("third_party/rcheevos");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut sdk = cc::Build::new();
    sdk.include(root.join("include"))
        .include(root.join("third_party/cjson"))
        .include(rc.join("include"))
        .include(rc.join("src"))
        .define("RC_DISABLE_LUA", None)
        .file(root.join("src/rl_achievements.c"))
        .file(root.join("src/rl_ra.c"))
        .file(root.join("third_party/cjson/cJSON.c"));
    for dir in ["src/runtime", "src/util"] {
        let mut files: Vec<_> = std::fs::read_dir(rc.join(dir))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "c"))
            .collect();
        files.sort();
        sdk.files(files);
    }
    sdk.compile("rl_achievements");
}
