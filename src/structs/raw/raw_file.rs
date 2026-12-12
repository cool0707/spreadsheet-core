use std::{
    io,
    io::Read,
    path::{
        Path,
        PathBuf,
    },
};

use crate::{
    reader::driver::{
        join_paths,
        zip_by_name,
    },
    structs::StringValue,
};

#[derive(Clone, Default, Debug)]
pub(crate) struct RawFile {
    file_target: StringValue,
    file_data:   Vec<u8>,
    source_file: Option<PathBuf>,
}
impl RawFile {
    #[inline]
    pub(crate) fn file_name(&self) -> &str {
        self.file_target().split('/').next_back().unwrap()
    }

    #[inline]
    pub(crate) fn make_rel_name(&self) -> String {
        format!("_rels/{}.rels", self.file_name())
    }

    #[inline]
    pub(crate) fn path(&self) -> String {
        let mut v: Vec<&str> = self.file_target().split('/').collect();
        v.pop();
        v.join("/")
    }

    #[inline]
    pub(crate) fn extension(&self) -> String {
        self.file_name()
            .rsplit_once('.')
            .map(|(_, ext)| ext.to_lowercase())
            .unwrap()
    }

    #[inline]
    pub(crate) fn file_target(&self) -> &str {
        self.file_target.value_str()
    }

    #[inline]
    pub(crate) fn set_file_target<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.file_target.set_value(value);
        self
    }

    #[inline]
    pub(crate) fn file_data(&self) -> &[u8] {
        &self.file_data
    }

    #[inline]
    pub(crate) fn set_file_data(&mut self, value: &[u8]) -> &mut Self {
        self.file_data = value.into();
        self
    }

    #[inline]
    pub(crate) fn set_source_file<P: AsRef<Path>>(&mut self, value: P) -> &mut Self {
        self.source_file = Some(value.as_ref().to_path_buf());
        self
    }

    pub(crate) fn set_attributes<R: Read + io::Seek>(
        &mut self,
        arv: &mut zip::read::ZipArchive<R>,
        base_path: &str,
        target: &str,
    ) {
        let path_str = join_paths(base_path, target);
        let Ok(file) = zip_by_name(arv, &path_str) else {
            // File not found in archive — skip gracefully.
            self.set_file_target(path_str);
            return;
        };
        let mut r = io::BufReader::new(file);
        let mut buf = Vec::new();
        if r.read_to_end(&mut buf).is_err() {
            self.set_file_target(path_str);
            return;
        }

        self.set_file_target(path_str);
        self.file_data = crate::reader::driver::xml_as_utf8(buf);
    }

    pub(crate) fn set_attributes_from_source<R: Read + io::Seek, P: AsRef<Path>>(
        &mut self,
        arv: &mut zip::read::ZipArchive<R>,
        base_path: &str,
        target: &str,
        source_file: P,
    ) {
        self.set_attributes(arv, base_path, target);
        self.set_source_file(source_file);
    }
}
