//! Count reads at the compiler's file boundary. rustc may return
//! one SourceFile for several reads, even when the second read is
//! for include_bytes! and creates no second item.
use rustc_interface::Config;
use rustc_span::source_map::{FileLoader, RealFileLoader};
use serde::{Deserialize, Serialize};
use std::{
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Identity(
    #[cfg(any(unix, windows))] u64,
    #[cfg(any(unix, windows))] u64,
    #[cfg(not(any(unix, windows)))] PathBuf,
);

impl Identity {
    pub fn of(path: &Path) -> io::Result<Self> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let m = path.metadata()?;
            Ok(Self(m.dev(), m.ino()))
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            let m = path.metadata()?;
            let (volume, index) = m
                .volume_serial_number()
                .zip(m.file_index())
                .ok_or_else(|| io::Error::other("missing file identity"))?;
            Ok(Self(volume.into(), index))
        }
        #[cfg(not(any(unix, windows)))]
        {
            path.canonicalize().map(Self)
        }
    }
}

#[derive(Default, Clone)]
pub(crate) struct Reads(Arc<Mutex<Vec<Identity>>>);

impl Reads {
    // Each compilation gets a fresh log. In particular the preliminary
    // expansion of a snippet need not be its final compilation.
    pub fn observe(config: &mut Config) -> Self {
        let reads = Self::default();
        let loader = config
            .file_loader
            .take()
            .unwrap_or_else(|| Box::new(RealFileLoader));
        config.file_loader = Some(Box::new(Observer {
            loader,
            reads: reads.clone(),
        }));
        reads
    }

    pub(super) fn inputs(&self) -> Vec<Identity> {
        self.0.lock().unwrap().clone()
    }
}

struct Observer {
    loader: Box<dyn FileLoader + Send + Sync>,
    reads: Reads,
}

impl Observer {
    fn record(&self, path: &Path) -> io::Result<()> {
        let id = Identity::of(path)?;
        self.reads.0.lock().unwrap().push(id);
        Ok(())
    }
}

impl FileLoader for Observer {
    fn file_exists(&self, path: &Path) -> bool {
        self.loader.file_exists(path)
    }

    fn read_file(&self, path: &Path) -> io::Result<String> {
        let text = self.loader.read_file(path)?;
        self.record(path)?;
        Ok(text)
    }

    fn read_binary_file(&self, path: &Path) -> io::Result<Arc<[u8]>> {
        let bytes = self.loader.read_binary_file(path)?;
        self.record(path)?;
        Ok(bytes)
    }

    fn current_directory(&self) -> io::Result<PathBuf> {
        self.loader.current_directory()
    }
}
