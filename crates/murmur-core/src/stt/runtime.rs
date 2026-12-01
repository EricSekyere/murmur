use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const ORT_VERSION: &str = "1.23.0";

/// Murmur's own releases host the archives: microsoft/onnxruntime's GitHub
/// releases disappeared in November 2026. `scripts/repackage_ort.py` rebuilds
/// them from Microsoft's NuGet package with the same names and layout and
/// prints the pins below; each version lives on a release tagged `ort-v<version>`.
const ORT_RELEASE_URL: &str = "https://github.com/EricSekyere/murmur/releases/download";

/// Pinned SHA256 of the ONNX Runtime release archive for this platform. The
/// repackaging is deterministic, so the hashes are stable. Every target
/// `download_url()` can fetch is pinned so the checksum gate never degrades to
/// a warning; keep these in step with `download_url()` and re-pin on every
/// ORT_VERSION bump.
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
const ORT_ARCHIVE_SHA256: &str = "b35b801c2eca01a6ae8700159ae8ff0ba38fcdf3ba831e0a3216a3c81df30563";

#[cfg(all(target_os = "windows", target_arch = "aarch64"))]
const ORT_ARCHIVE_SHA256: &str = "efbf6f1ebfebd7a5c517680c636fe1935dfd2803e98936ce231f56fedc2b663b";

// The osx-universal2 archive covers both Apple Silicon and Intel.
#[cfg(target_os = "macos")]
const ORT_ARCHIVE_SHA256: &str = "b5e4aeafe68b20fafd55835be3bce3f4f8643790ed5ca1a22acea56acaec210a";

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const ORT_ARCHIVE_SHA256: &str = "3c5856f5b9f5373e1a17e8690994c7130934b91091b40be4f5545dd2c6dcb0b6";

#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
const ORT_ARCHIVE_SHA256: &str = "3b891075514bd99d2eda339f0ed71e170905f91c63dc349bea501b1c97449ac9";

#[cfg(not(any(
    all(target_os = "windows", target_arch = "x86_64"),
    all(target_os = "windows", target_arch = "aarch64"),
    target_os = "macos",
    all(target_os = "linux", target_arch = "x86_64"),
    all(target_os = "linux", target_arch = "aarch64")
)))]
compile_error!(
    "No ONNX Runtime archive is pinned for this target. `download_url()` cannot build a URL for it \
     either, so the download would be both impossible and unverifiable. Add the target's release \
     asset URL and its SHA256 above before building here."
);

/// ONNX Runtime DLL filename for the current platform.
#[cfg(target_os = "windows")]
const DLL_FILENAME: &str = "onnxruntime.dll";

#[cfg(target_os = "macos")]
const DLL_FILENAME: &str = "libonnxruntime.dylib";

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
const DLL_FILENAME: &str = "libonnxruntime.so";

/// Download URL for the ONNX Runtime release archive.
fn download_url() -> String {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        format!(
            "{ORT_RELEASE_URL}/ort-v{v}/onnxruntime-win-x64-{v}.zip",
            v = ORT_VERSION
        )
    }

    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    {
        format!(
            "{ORT_RELEASE_URL}/ort-v{v}/onnxruntime-win-arm64-{v}.zip",
            v = ORT_VERSION
        )
    }

    #[cfg(target_os = "macos")]
    {
        format!(
            "{ORT_RELEASE_URL}/ort-v{v}/onnxruntime-osx-universal2-{v}.tgz",
            v = ORT_VERSION
        )
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        format!(
            "{ORT_RELEASE_URL}/ort-v{v}/onnxruntime-linux-x64-{v}.tgz",
            v = ORT_VERSION
        )
    }

    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        format!(
            "{ORT_RELEASE_URL}/ort-v{v}/onnxruntime-linux-aarch64-{v}.tgz",
            v = ORT_VERSION
        )
    }
}

/// Directory where the ONNX Runtime DLL is cached.
pub fn ort_dir() -> Result<PathBuf> {
    let dir = crate::fsutil::data_base_dir()
        .ok_or_else(|| anyhow::anyhow!("Could not determine data directory"))?
        .join("murmur")
        .join("onnxruntime");
    Ok(dir)
}

/// The copy a macOS release ships in `Murmur.app/Contents/Frameworks`, given the
/// app's executable (`Contents/MacOS/<exe>`). The release build re-signs it with
/// the app's Team ID, so a signed app can load it with library validation on;
/// a downloaded copy keeps Microsoft's signature and is refused.
#[cfg(target_os = "macos")]
fn bundled_dll_path_for(exe: &Path) -> Option<PathBuf> {
    let contents = exe.parent()?.parent()?;
    let dylib = contents.join("Frameworks").join(DLL_FILENAME);
    dylib.is_file().then_some(dylib)
}

/// Full path to the ONNX Runtime DLL: the app bundle's own copy on a macOS
/// release, otherwise the one [`download`] caches in the data directory.
pub fn dll_path() -> Result<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let bundled = std::env::current_exe()
            .ok()
            .and_then(|exe| bundled_dll_path_for(&exe));
        if let Some(bundled) = bundled {
            return Ok(bundled);
        }
    }
    Ok(ort_dir()?.join(DLL_FILENAME))
}

/// Whether the ONNX Runtime DLL is available, either bundled with the app or
/// already downloaded.
pub fn is_downloaded() -> bool {
    dll_path().map(|p| p.exists()).unwrap_or(false)
}

/// Download the ONNX Runtime DLL from Microsoft's GitHub releases.
///
/// Downloads the release archive (resuming an interrupted transfer from its
/// `.partial` file), extracts the shared library, and caches it in the app
/// data directory. Returns the path to the extracted DLL.
pub async fn download() -> Result<PathBuf> {
    download_with_progress(|_, _| {}).await
}

/// Download the ONNX Runtime DLL with a progress callback.
///
/// The callback receives `(bytes_downloaded, total_bytes)`.
pub async fn download_with_progress<F>(on_progress: F) -> Result<PathBuf>
where
    F: Fn(u64, Option<u64>),
{
    let dir = ort_dir()?;
    let url = download_url();
    tracing::info!("Downloading ONNX Runtime v{} from {}", ORT_VERSION, url);

    let archive_name = url.rsplit('/').next().unwrap_or("onnxruntime-archive");
    let archive_path = dir.join(archive_name);
    crate::download::fetch_to_file(
        &url,
        &archive_path,
        ORT_ARCHIVE_SHA256,
        "ONNX Runtime archive",
        on_progress,
    )
    .await?;

    let bytes = tokio::fs::read(&archive_path)
        .await
        .context("Failed to read ONNX Runtime archive")?;
    tracing::info!("Downloaded {} bytes, extracting DLL...", bytes.len());

    let dir_clone = dir.clone();
    let extracted = tokio::task::spawn_blocking(move || extract_dll(&bytes, &dir_clone))
        .await
        .context("Extraction task panicked")?;
    // The verified archive only exists to be extracted; drop it on failure
    // too, so a retry starts clean instead of trusting a half-used file.
    let _ = tokio::fs::remove_file(&archive_path).await;
    extracted.context("Failed to extract ONNX Runtime DLL")?;

    let path = dir.join(DLL_FILENAME);
    tracing::info!("ONNX Runtime DLL ready at {}", path.display());
    Ok(path)
}

/// Extract the DLL from a ZIP archive (Windows).
#[cfg(target_os = "windows")]
fn extract_dll(archive_bytes: &[u8], dest_dir: &Path) -> Result<()> {
    use std::io::Cursor;

    let reader = Cursor::new(archive_bytes);
    let mut archive = zip::ZipArchive::new(reader).context("Failed to read ZIP archive")?;

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).context("Failed to read ZIP entry")?;
        // zip 9 returns a Result here, failing on a non-UTF-8 entry name.
        // Such an entry cannot be the DLL we are looking for, so skip it
        // rather than abandoning the archive.
        let Ok(name) = entry.name().map(|n| n.to_string()) else {
            continue;
        };

        // The DLL is at <prefix>/lib/onnxruntime.dll inside the archive
        if name.ends_with(&format!("/lib/{}", DLL_FILENAME)) || name == DLL_FILENAME {
            let dest = dest_dir.join(DLL_FILENAME);
            // Extract to memory, then write atomically: a partial write at the
            // final path passes the exists() check forever and permanently
            // breaks every ORT consumer until manually deleted.
            let mut buf = Vec::with_capacity(entry.size() as usize);
            std::io::copy(&mut entry, &mut buf).context("Failed to extract DLL from archive")?;
            crate::fsutil::atomic_write(&dest, &buf)
                .with_context(|| format!("Failed to write {}", dest.display()))?;
            tracing::info!("Extracted {} ({} bytes)", name, buf.len());
            return Ok(());
        }
    }

    anyhow::bail!(
        "Could not find {} in the ONNX Runtime archive",
        DLL_FILENAME
    )
}

/// Extract the DLL from a .tgz archive (macOS/Linux).
#[cfg(not(target_os = "windows"))]
fn extract_dll(archive_bytes: &[u8], dest_dir: &Path) -> Result<()> {
    use flate2::read::GzDecoder;
    use std::io::Cursor;

    let reader = Cursor::new(archive_bytes);
    let gz = GzDecoder::new(reader);
    let mut archive = tar::Archive::new(gz);

    for entry in archive.entries().context("Failed to read tar archive")? {
        let mut entry = entry.context("Failed to read tar entry")?;
        let path = entry
            .path()
            .context("Failed to read entry path")?
            .into_owned();

        if let Some(name) = path.file_name()
            && name.to_str() == Some(DLL_FILENAME)
        {
            let dest = dest_dir.join(DLL_FILENAME);
            // Extract to memory, then write atomically: a partial write at the
            // final path passes the exists() check forever and permanently
            // breaks every ORT consumer until manually deleted.
            let mut buf = Vec::new();
            std::io::copy(&mut entry, &mut buf).context("Failed to extract DLL from archive")?;
            crate::fsutil::atomic_write(&dest, &buf)
                .with_context(|| format!("Failed to write {}", dest.display()))?;
            tracing::info!("Extracted {}", path.display());
            return Ok(());
        }
    }

    anyhow::bail!(
        "Could not find {} in the ONNX Runtime archive",
        DLL_FILENAME
    )
}

static ORT_INITIALIZED: OnceLock<Result<(), String>> = OnceLock::new();

/// Initialize the ONNX Runtime environment with the downloaded DLL.
///
/// Must be called before any ort session creation (e.g., before parakeet-rs).
/// Thread-safe; only the first call performs initialization, subsequent calls are no-ops.
pub fn init_ort() -> Result<()> {
    let path = dll_path().context("Failed to determine ORT DLL path")?;

    if !path.exists() {
        anyhow::bail!(
            "ONNX Runtime DLL not found at {}. Download it first.",
            path.display()
        );
    }

    let result = ORT_INITIALIZED.get_or_init(|| {
        tracing::info!("Initializing ONNX Runtime from {}", path.display());
        match ort::init_from(&path) {
            Ok(builder) => {
                builder.commit();
                tracing::info!("ONNX Runtime initialized successfully");
                Ok(())
            }
            Err(e) => {
                tracing::error!("ONNX Runtime init_from failed: {}", e);
                Err(format!("{}", e))
            }
        }
    });

    match result {
        Ok(()) => Ok(()),
        Err(e) => {
            tracing::error!("ONNX Runtime initialization failed (cached error): {}", e);
            Err(anyhow::anyhow!("ONNX Runtime initialization failed: {}", e))
        }
    }
}

/// Apply the low-memory ORT session options shared by every in-process model
/// (Parakeet, Silero VAD, the Help embedder). Call on a fresh builder before
/// `commit_*`.
///
/// Disables two ORT defaults that bloat the resident set of a long-lived app
/// running short, bursty inferences:
/// - the CPU memory **arena**, which keeps each session's peak inference
///   activations reserved for the session's whole lifetime and never returns
///   them to the OS, so the app stays pinned at its busiest size even while
///   idle between utterances;
/// - the memory-**pattern** planner, which pre-reserves one contiguous
///   activation buffer sized for static shapes — wasted on our
///   variable-length audio inputs.
///
/// The trade is a little more per-inference allocation for a markedly smaller
/// idle resident set, which suits a dictation tool that sits idle between
/// phrases.
pub fn apply_low_memory(
    builder: ort::session::builder::SessionBuilder,
) -> ort::Result<ort::session::builder::SessionBuilder> {
    builder
        .with_memory_pattern(false)?
        .with_execution_providers([ort::ep::CPU::default().with_arena_allocator(false).build()])
}

/// Session tuning for the small models that run on every captured frame.
///
/// ORT defaults an intra-op pool to one thread per logical core and lets
/// those threads spin before parking. That is right for one big inference and
/// wrong for a ~1 MB model scored 12 times a second: the pool never idles long
/// enough to park, so the spin is nearly continuous and costs orders of
/// magnitude more than the inference it is waiting on. Measured on a 16-core
/// machine, always-listening idled at 143 CPU-seconds per 15 s of wall clock
/// against 0.03 with the feature off.
///
/// These models are far too small to parallelize usefully, so one thread is
/// not a compromise; splitting them across cores costs more in coordination
/// than it saves in compute.
pub fn apply_realtime(
    builder: ort::session::builder::SessionBuilder,
) -> ort::Result<ort::session::builder::SessionBuilder> {
    apply_low_memory(builder)?
        .with_intra_threads(1)?
        .with_intra_op_spinning(false)?
        .with_inter_op_spinning(false)
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    fn app_bundle(root: &Path) -> PathBuf {
        let exe = root.join("Murmur.app/Contents/MacOS/murmur-app");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        std::fs::create_dir_all(root.join("Murmur.app/Contents/Frameworks")).unwrap();
        std::fs::write(&exe, b"").unwrap();
        exe
    }

    #[test]
    fn finds_the_dylib_shipped_in_the_app_bundle() {
        let dir = tempfile::tempdir().unwrap();
        let exe = app_bundle(dir.path());
        let dylib = dir
            .path()
            .join("Murmur.app/Contents/Frameworks/libonnxruntime.dylib");
        std::fs::write(&dylib, b"").unwrap();

        assert_eq!(bundled_dll_path_for(&exe), Some(dylib));
    }

    #[test]
    fn no_bundled_dylib_outside_a_release_bundle() {
        let dir = tempfile::tempdir().unwrap();
        let exe = app_bundle(dir.path());

        assert_eq!(bundled_dll_path_for(&exe), None);
    }
}
