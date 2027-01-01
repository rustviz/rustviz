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

// Keep the request separate from its answer. rustc's source map
// may contain only one SourceFile even after a second successful
// read of the same bytes. One slot belongs to one invocation of
// the loader, whether it returns text or bytes.
struct Request {
    path: PathBuf,
    answer: Option<Result<Identity, ()>>,
}

#[derive(Default, Clone)]
pub(crate) struct Reads(Arc<Mutex<Vec<Request>>>);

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

    // Materialize the successes, in request order. A missing
    // answer is different from a failed attempt to open a file.
    pub(super) fn inputs(&self) -> io::Result<Vec<Identity>> {
        let mut ids = Vec::new();
        for request in self.0.lock().unwrap().iter() {
            if let Ok(id) = request
                .answer
                .as_ref()
                .ok_or_else(|| io::Error::other("unfinished source read"))?
            {
                ids.push(id.clone());
            }
        }
        Ok(ids)
    }

    // Check the list used for admission and cross-target selection
    // against actual request paths, including order and multiplicity.
    pub(super) fn verify(&self, inputs: &[Identity]) -> io::Result<()> {
        let mut remaining = inputs.iter();
        for request in self.0.lock().unwrap().iter() {
            match &request.answer {
                Some(Err(())) => continue,
                Some(Ok(id))
                    if remaining.next() == Some(id) && *id == Identity::of(&request.path)? =>
                {
                    ()
                }
                _ => return Err(io::Error::other("incomplete source read log")),
            }
        }
        if remaining.next().is_some() {
            return Err(io::Error::other("extra source read"));
        }
        Ok(())
    }
}

struct Observer {
    loader: Box<dyn FileLoader + Send + Sync>,
    reads: Reads,
}

impl Observer {
    // Register the request before passing control to the loader.
    // Never hold a lock across the call or key a reply by filename.
    fn load<T>(
        &self,
        path: &Path,
        read: impl FnOnce(&dyn FileLoader, &Path) -> io::Result<T>,
    ) -> io::Result<T> {
        let index = {
            let mut log = self.reads.0.lock().unwrap();
            let i = log.len();
            log.push(Request {
                path: path.to_owned(),
                answer: None,
            });
            i
        };
        let result = read(&*self.loader, path);
        let answer = match &result {
            Ok(_) => Ok(Identity::of(path)?),
            Err(_) => Err(()),
        };
        self.reads.0.lock().unwrap()[index].answer = Some(answer);
        result
    }
}

impl FileLoader for Observer {
    fn file_exists(&self, path: &Path) -> bool {
        self.loader.file_exists(path)
    }

    fn read_file(&self, path: &Path) -> io::Result<String> {
        self.load(path, |loader, p| loader.read_file(p))
    }

    fn read_binary_file(&self, path: &Path) -> io::Result<Arc<[u8]>> {
        self.load(path, |loader, p| loader.read_binary_file(p))
    }

    fn current_directory(&self) -> io::Result<PathBuf> {
        self.loader.current_directory()
    }
}

#[test]
fn every_successful_request_requires_its_own_response() {
    let reads = Reads::default();
    let source = Observer {
        loader: Box::new(RealFileLoader),
        reads: reads.clone(),
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let file = root.join("src/lib.rs");
    source.read_file(&file).unwrap();
    assert!(source.read_file(&root.join("src/lib.rs/no-file")).is_err());
    source.read_binary_file(&file).unwrap();
    source.read_file(&root.join("Cargo.toml")).unwrap();
    let mut successful = reads.inputs().unwrap();
    assert_eq!(successful.len(), 3);
    reads.verify(&successful).unwrap();
    assert!(reads.verify(&successful[1..]).is_err());
    successful.swap(1, 2);
    assert!(reads.verify(&successful).is_err());
    successful.swap(1, 2);
    // Missing the second response would hide the repeated use.
    reads.0.lock().unwrap()[2].answer = None;
    assert!(reads.inputs().is_err());
    assert!(reads.verify(&successful).is_err());
    assert!(reads.verify(&successful[1..]).is_err());
}
