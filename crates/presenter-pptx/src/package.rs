use crate::{Error, Result};
use roxmltree::{Document, ParsingOptions};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{Cursor, Read},
};
pub const MAX_PACKAGE: usize = 256 * 1024 * 1024;
const MAX_TOTAL: u64 = 512 * 1024 * 1024;
const MAX_ENTRY: u64 = 128 * 1024 * 1024;
const MAX_XML: usize = 16 * 1024 * 1024;
#[derive(Debug, Clone)]
pub struct Relationship {
    pub kind: String,
    pub target: Option<String>,
}
pub struct Package {
    pub files: BTreeMap<String, Vec<u8>>,
}
impl Package {
    pub fn read(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > MAX_PACKAGE {
            return Err(Error::Limit("package exceeds 256 MiB"));
        }
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes))?;
        if zip.len() > 4096 {
            return Err(Error::Limit("more than 4096 package entries"));
        }
        let (mut total, mut names) = (0u64, BTreeSet::new());
        for i in 0..zip.len() {
            let entry = zip.by_index(i)?;
            let name = entry.name();
            if !safe_entry(name) || entry.enclosed_name().is_none() {
                return Err(Error::UnsafePath(name.to_owned()));
            }
            if entry
                .unix_mode()
                .is_some_and(|mode| mode & 0o170000 == 0o120000)
            {
                return Err(Error::UnsafePath("symbolic links are not accepted".into()));
            }
            if !names.insert(name.to_lowercase()) {
                return Err(Error::Invalid("duplicate package entry".into()));
            }
            if entry.size() > MAX_ENTRY {
                return Err(Error::Limit("one part exceeds 128 MiB"));
            }
            total = total
                .checked_add(entry.size())
                .ok_or(Error::Limit("invalid package size"))?;
            if total > MAX_TOTAL {
                return Err(Error::Limit("uncompressed package exceeds 512 MiB"));
            }
            if (name.ends_with(".xml") || name.ends_with(".rels")) && entry.size() > MAX_XML as u64
            {
                return Err(Error::Limit("XML part exceeds 16 MiB"));
            }
        }
        let mut files = BTreeMap::new();
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i)?;
            if entry.is_dir() {
                continue;
            }
            let mut data = Vec::new();
            entry.by_ref().take(MAX_ENTRY + 1).read_to_end(&mut data)?;
            if data.len() as u64 > MAX_ENTRY {
                return Err(Error::Limit("decompressed part exceeds limit"));
            }
            files.insert(entry.name().to_owned(), data);
        }
        if !files.contains_key("[Content_Types].xml") {
            return Err(Error::Invalid(
                "not an Open XML package: content types are missing".into(),
            ));
        }
        Ok(Self { files })
    }
    pub fn xml(&self, path: &str) -> Result<Document<'_>> {
        let bytes = self
            .files
            .get(path)
            .ok_or_else(|| Error::MissingPart(path.to_owned()))?;
        if bytes.len() > MAX_XML {
            return Err(Error::Limit("XML part exceeds 16 MiB"));
        }
        let text =
            std::str::from_utf8(bytes).map_err(|_| Error::Invalid("XML must be UTF-8".into()))?;
        // roxmltree refuses DTDs/entities by default; the node limit also bounds tree expansion.
        Ok(Document::parse_with_options(
            text,
            ParsingOptions {
                allow_dtd: false,
                nodes_limit: 250_000,
                ..Default::default()
            },
        )?)
    }
    pub fn relationships(&self, part: &str) -> Result<BTreeMap<String, Relationship>> {
        let (path, file) = part.rsplit_once('/').unwrap_or(("", part));
        let relpath = if path.is_empty() {
            format!("_rels/{file}.rels")
        } else {
            format!("{path}/_rels/{file}.rels")
        };
        if !self.files.contains_key(&relpath) {
            return Ok(BTreeMap::new());
        }
        let doc = self.xml(&relpath)?;
        let mut out = BTreeMap::new();
        for node in doc
            .root_element()
            .children()
            .filter(|n| n.has_tag_name("Relationship"))
        {
            let id = node
                .attribute("Id")
                .ok_or_else(|| Error::Invalid("relationship is missing Id".into()))?;
            let target = node
                .attribute("Target")
                .ok_or_else(|| Error::Invalid("relationship is missing Target".into()))?;
            let external = node.attribute("TargetMode") == Some("External");
            let target = if external {
                None
            } else {
                Some(resolve_target(part, target)?)
            };
            if out
                .insert(
                    id.to_owned(),
                    Relationship {
                        kind: node.attribute("Type").unwrap_or_default().to_owned(),
                        target,
                    },
                )
                .is_some()
            {
                return Err(Error::Invalid("duplicate relationship Id".into()));
            }
        }
        Ok(out)
    }
}
fn safe_entry(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('/')
        && !name.contains(['\\', ':', '\0'])
        && name
            .trim_end_matches('/')
            .split('/')
            .all(|c| !c.is_empty() && c != "." && c != "..")
}
pub fn resolve_target(part: &str, target: &str) -> Result<String> {
    let target = percent_encoding::percent_decode_str(target)
        .decode_utf8()
        .map_err(|_| Error::UnsafePath("relationship target is not UTF-8".into()))?;
    if target.is_empty() || target.starts_with("//") || target.contains(['\\', ':', '\0', '?', '#'])
    {
        return Err(Error::UnsafePath(
            "invalid internal relationship URI".into(),
        ));
    }
    let mut components: Vec<&str> = if target.starts_with('/') {
        vec![]
    } else {
        part.rsplit_once('/')
            .map(|(parent, _)| parent.split('/').collect())
            .unwrap_or_default()
    };
    for component in target.trim_start_matches('/').split('/') {
        match component {
            ".." => {
                if components.pop().is_none() {
                    return Err(Error::UnsafePath(
                        "relationship escapes package root".into(),
                    ));
                }
            }
            "." => {}
            "" => {
                return Err(Error::UnsafePath(
                    "empty relationship path component".into(),
                ));
            }
            value => components.push(value),
        }
    }
    if components.is_empty() {
        return Err(Error::UnsafePath(
            "relationship does not identify a part".into(),
        ));
    }
    Ok(components.join("/"))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn target_resolution_allows_in_package_parents_and_rejects_escape() {
        assert_eq!(
            resolve_target("ppt/slides/slide1.xml", "../media/a%20b.png").unwrap(),
            "ppt/media/a b.png"
        );
        assert_eq!(
            resolve_target("ppt/slides/slide1.xml", "/ppt/media/a.png").unwrap(),
            "ppt/media/a.png"
        );
        for target in [
            "../../../outside.png",
            "%2e%2e/%2e%2e/%2e%2e/a",
            "file:///a",
            "C:/secret",
            "..\\outside",
            "//outside",
            "../a?secret",
        ] {
            assert!(
                resolve_target("ppt/slides/slide1.xml", target).is_err(),
                "{target}"
            );
        }
    }
}
