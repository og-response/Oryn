use std::ffi::OsStr;
use std::path::Path;

const VERSIONS: [&str; 6] = [".git", ".hg", ".svn", ".bzr", ".jj", "_darcs"];

const PACKAGES: [&str; 20] = [
    "app",
    "appex",
    "band",
    "bundle",
    "component",
    "fcpbundle",
    "framework",
    "imovielibrary",
    "kext",
    "logicx",
    "musiclibrary",
    "photoslibrary",
    "playground",
    "plugin",
    "prefpane",
    "rtfd",
    "tvlibrary",
    "vst3",
    "xcodeproj",
    "xcworkspace",
];

pub fn is_sealed(folder: &OsStr) -> bool {
    is_sealed_on(folder, cfg!(target_os = "macos"))
}

fn is_sealed_on(folder: &OsStr, mac: bool) -> bool {
    let ending = Path::new(folder).extension().filter(|_| mac);
    VERSIONS.iter().any(|name| folder == *name)
        || ending.is_some_and(|ending| PACKAGES.iter().any(|p| ending.eq_ignore_ascii_case(p)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_sealed_everywhere_and_packages_on_the_mac() {
        for mac in [true, false] {
            assert!(is_sealed_on(".git".as_ref(), mac));
            assert!(!is_sealed_on(".github".as_ref(), mac));
            assert!(!is_sealed_on("app".as_ref(), mac));
            assert_eq!(is_sealed_on("Photos.PhotosLibrary".as_ref(), mac), mac);
        }
        assert!(is_sealed(".svn".as_ref()));
    }
}
