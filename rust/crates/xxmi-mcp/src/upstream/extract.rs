//! Unpacks a tar stream into a directory, keeping only the text files worth browsing.
//! The filter is the safety net for a repository that suddenly ships gigabytes of textures.

use std::fs;
use std::io::{self, Read};
use std::path::Path;

use tar::{Archive, EntryType};

const TEXT_EXTENSIONS: [&str; 19] = [
    ".ini", ".md", ".txt", ".cpp", ".h", ".hpp", ".c", ".hlsl", ".hlsli", ".py", ".json", ".toml",
    ".j2", ".yml", ".yaml", ".sln", ".vcxproj", ".cs", ".bat",
];

pub const MAX_FILE_BYTES: u64 = 2_000_000;
pub const MAX_TOTAL_BYTES: u64 = 120_000_000;

fn extension_of(path: &str) -> String {
    path.rfind('.')
        .map_or_else(String::new, |dot| path[dot..].to_lowercase())
}

/// Whether `rel_path` (inside the repository, `/`-separated) should be kept,
/// given the repo's `TrackedRepo::dirs`.
pub fn keep_path(dirs: Option<&[&str]>, rel_path: &str) -> bool {
    if !TEXT_EXTENSIONS.contains(&extension_of(rel_path).as_str()) {
        return false;
    }
    let segments: Vec<&str> = rel_path.split('/').collect();
    if segments.iter().any(|s| *s == ".." || *s == ".git") {
        return false;
    }
    match dirs {
        None => true,
        Some(dirs) => segments.len() == 1 || dirs.contains(&segments[0].to_lowercase().as_str()),
    }
}

/// Extracts the tar stream into `dest` (created if missing); returns the bytes written.
pub fn extract_tar(reader: impl Read, dest: &Path, dirs: Option<&[&str]>) -> io::Result<u64> {
    fs::create_dir_all(dest)?;
    let mut total = 0;
    for entry in Archive::new(reader).entries()? {
        let mut entry = entry?;
        if entry.header().entry_type() != EntryType::Regular {
            continue;
        }
        let path = entry.path()?.to_string_lossy().replace('\\', "/");
        let size = entry.header().size()?;
        if path.is_empty()
            || path.starts_with('/')
            || !keep_path(dirs, &path)
            || size > MAX_FILE_BYTES
        {
            continue;
        }

        total += size;
        if total > MAX_TOTAL_BYTES {
            return Err(io::Error::other("archive exceeds the size cap"));
        }
        let target = dest.join(&path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = fs::File::create(&target)?;
        io::copy(&mut entry, &mut file)?;
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repos::find_repo;

    fn keeps(alias: &str, rel_path: &str) -> bool {
        keep_path(find_repo(alias).unwrap().dirs, rel_path)
    }

    #[test]
    fn keeps_text_files_only() {
        assert!(keeps("zzmi", "ZZMI/d3dx.ini"));
        assert!(!keeps("zzmi", "ZZMI/tex.dds"));
        assert!(!keeps("zzmi", "a/../b.ini"));
        assert!(!keeps("zzmi", ".git/config.ini"));
    }

    #[test]
    fn dll_repos_keep_the_extractor_inputs() {
        assert!(keeps("dll", "DirectX11/CommandList.cpp"));
        assert!(keeps("dll", "D3DCompiler/main.cpp"));
        assert!(keeps("dll", "Injector/main.cpp"));
        assert!(keeps("dll", "InjectorLib/Injector.cpp"));
        assert!(keeps("dll", "docs/guide.md"));
        assert!(keeps("dll", "README.md"));
        assert!(!keeps("dll", "Libs/zlib/zlib.h"));
        assert!(!keeps("dll", "Script/Ini/IniParser.cpp"));
        assert!(!keeps("migoto", "docs/guide.md"));
    }

    #[test]
    fn the_dll_fork_keeps_its_own_layout() {
        for path in [
            "Graphics/DirectX11/Commands/CommandList.cpp",
            "Script/Ini/IniParser.cpp",
            "Core/Logging/log.h",
            "Platform/Windows/Root/DllMain.cpp",
            "docs/README.md",
            "README.md",
        ] {
            assert!(keeps("dll-fork", path), "{path}");
        }

        for path in [
            "ThirdPartyLibs/zlib/zlib.h",
            "Dependencies/d3dx.ini",
            "TestShaders/GameExamples/shader.txt",
            "D3D_Shaders/Assembler.cpp",
            "vcpkg-overlays/ports/vcpkg.json",
            "build/version.generated.h",
            "Graphics/DirectX11/Fonts/font.spritefont",
        ] {
            assert!(!keeps("dll-fork", path), "{path}");
        }
    }
}
