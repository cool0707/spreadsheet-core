#[derive(Clone, Default)]
pub struct MediaObject {
    title: Box<str>,
    name:  Box<str>,
    /// (Shared by its copies: a command that puts a drawing back keeps one.)
    data:  std::sync::Arc<[u8]>,
}
impl std::fmt::Debug for MediaObject {
    /// The data as its length and a hash of it (the data of a picture is
    /// large, and `Debug` of a model tells whether it changed).
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use std::hash::{
            Hash,
            Hasher,
        };
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.data.hash(&mut hasher);
        f.debug_struct("MediaObject")
            .field("title", &self.title)
            .field("name", &self.name)
            .field("data", &format_args!("{} bytes, {:016x}", self.data.len(), hasher.finish()))
            .finish()
    }
}

impl MediaObject {
    #[inline]
    pub fn image_title(&self) -> &str {
        &self.title
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use image_title()")]
    pub fn get_image_title(&self) -> &str {
        self.image_title()
    }

    #[inline]
    pub fn set_image_title<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.title = value.into().into_boxed_str();
        self
    }

    #[inline]
    pub fn image_name(&self) -> &str {
        &self.name
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use image_name()")]
    pub fn get_image_name(&self) -> &str {
        self.image_name()
    }

    #[inline]
    pub fn set_image_name<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.name = value.into().into_boxed_str();
        self
    }

    #[inline]
    pub fn image_data(&self) -> &[u8] {
        &self.data
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use image_data()")]
    pub fn get_image_data(&self) -> &[u8] {
        self.image_data()
    }

    #[inline]
    pub fn set_image_data(&mut self, value: impl Into<Vec<u8>>) -> &mut Self {
        self.data = value.into().into();
        self
    }

    /// The id of the relationship of the part being written to the
    /// picture.
    pub(crate) fn rid(&self, rels: &mut crate::writer::relationships::PartRelationships) -> String {
        rels.add(
            crate::helper::const_str::IMAGE_NS,
            &format!("../media/{}", self.name),
        )
    }
}
