//! Installed `Playlists/Library`, `Playlists/Media`, and raw PlaylistDocument files.
//! This preserves the original tree and bytes; a flat application playlist is only a projection.
use crate::{CompatError, MAX_DOCUMENT, Result, id, native_media, wire::Message};
use presenter_core::{Color, MediaAsset};
use std::collections::{HashMap, HashSet};

/// Edits to an existing native tree. Keys are the original native UUID strings.
///
/// An order is the complete ordered subset to retain in that parent; omitted
/// entries are removed. Entries cannot be created, reparented or assigned new
/// identities. Empty maps leave that part of the native document untouched.
#[derive(Debug, Clone, Default)]
pub struct NativePlaylistEdits {
    pub node_names: HashMap<String, String>,
    pub item_names: HashMap<String, String>,
    pub children_order: HashMap<String, Vec<String>>,
    pub items_order: HashMap<String, Vec<String>>,
    /// `true` hides an existing modern PlaylistItem. Legacy Cue items have no
    /// corresponding native hidden field and reject this edit.
    pub hidden_items: HashMap<String, bool>,
    pub presentation_links: HashMap<String, NativePresentationLinkEdit>,
}

/// A patch to an existing, direct PlaylistItem.Presentation reference.
#[derive(Debug, Clone, Default)]
pub struct NativePresentationLinkEdit {
    /// Relative to the exported resource, with `/` separators. The caller owns
    /// copying the referenced presentation; this operation does not package it.
    pub resource_relative_path: Option<String>,
    /// None preserves the arrangement; Some(None) selects Original;
    /// Some(Some(uuid)) selects the specified native arrangement UUID.
    pub arrangement: Option<Option<String>>,
}

#[derive(Debug, Clone)]
pub struct NativePlaylistItem {
    pub id: String,
    pub name: String,
    pub presentation_path: Option<String>,
    pub arrangement: Option<String>,
    pub media: Vec<MediaAsset>,
    pub header: bool,
    pub header_color: Option<Color>,
    pub placeholder: bool,
    pub hidden: bool,
}
#[derive(Debug, Clone)]
pub struct NativePlaylistNode {
    pub id: String,
    pub name: String,
    /// Native Type value (0 unknown, 1 playlist, 2 group, 3 smart, 4 root).
    pub kind: u64,
    pub items: Vec<NativePlaylistItem>,
    pub children: Vec<NativePlaylistNode>,
}
#[derive(Debug, Clone)]
pub struct ProPlaylistDocument {
    source: Vec<u8>,
    message: Message,
    root: NativePlaylistNode,
    warnings: Vec<String>,
    pub kind: u64,
}
impl ProPlaylistDocument {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > MAX_DOCUMENT {
            return Err(CompatError::Malformed("playlist exceeds 128 MiB".into()));
        }
        let message = Message::parse(bytes)?;
        let kind = message.uint(2);
        if !(1..=3).contains(&kind) || message.field(3).is_none() {
            return Err(CompatError::Malformed("not a PlaylistDocument".into()));
        }
        let mut count = PlaylistCounts::default();
        let mut warnings = vec![];
        let root = parse_node(&message.child(3)?, 0, &mut count, &mut warnings)?;
        Ok(Self {
            source: bytes.to_vec(),
            message,
            root,
            warnings,
            kind,
        })
    }
    pub fn root(&self) -> &NativePlaylistNode {
        &self.root
    }
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }
    pub fn original_bytes(&self) -> &[u8] {
        &self.source
    }
    /// Rename tree nodes without changing items, links, PCO data or unknown fields.
    pub fn export_renamed(&self, names: &HashMap<String, String>) -> Result<Vec<u8>> {
        self.export_edited(&NativePlaylistEdits {
            node_names: names.clone(),
            ..Default::default()
        })
    }
    /// Apply conservative edits to the preserved native tree.
    ///
    /// Duplicate identities, mixed legacy/modern collections, edits to removed
    /// entries, smart/Planning Center structural edits and known references to
    /// removed entries are refused. Unknown fields of every retained entry stay
    /// byte-for-byte intact; a no-op returns the exact original document bytes.
    /// This does not claim native-application round-trip acceptance.
    pub fn export_edited(&self, edits: &NativePlaylistEdits) -> Result<Vec<u8>> {
        if edits.is_empty() {
            return Ok(self.source.clone());
        }
        let mut original_nodes = HashSet::new();
        let mut original_items = HashSet::new();
        collect_identities(&self.root, &mut original_nodes, &mut original_items)?;
        let mut root = self.message.child(3)?;
        let mut consumed = NativePlaylistEdits::default();
        edit_node(&mut root, edits, &mut consumed, 0)?;
        edits.check_consumed(&consumed)?;
        let mut message = self.message.clone();
        message.set_child(3, &root);
        let out = message.encode();
        if out.len() > MAX_DOCUMENT {
            return Err(CompatError::Malformed(
                "edited playlist exceeds 128 MiB".into(),
            ));
        }
        let parsed = Self::parse(&out)?;
        let mut retained_nodes = HashSet::new();
        let mut retained_items = HashSet::new();
        collect_identities(&parsed.root, &mut retained_nodes, &mut retained_items)?;
        let removed_nodes: HashSet<String> = original_nodes
            .difference(&retained_nodes)
            .cloned()
            .collect();
        let mut removed_items: HashSet<String> = original_items
            .difference(&retained_items)
            .cloned()
            .collect();
        // A modern item's inner Cue may use another UUID, also referenced by
        // completion_target_uuid. Removed Cue identities need the same guard.
        if !removed_nodes.is_empty() || !removed_items.is_empty() {
            let original_cues = cue_identities(&self.message.child(3)?, 0)?;
            let retained_cues = cue_identities(&root, 0)?;
            removed_items.extend(original_cues.difference(&retained_cues).cloned());
        }
        for number in [3, 5, 6] {
            if message.field(number).is_some() {
                check_references(&message.child(number)?, &removed_nodes, &removed_items, 0)?;
            }
        }
        Ok(out)
    }
}
pub(crate) fn parse_item(item: &Message, warnings: &mut Vec<String>) -> Result<NativePlaylistItem> {
    let presentation = if item.field(4).is_some() {
        Some(item.child(4)?)
    } else {
        None
    };
    let mut media = vec![];
    if item.field(5).is_some() {
        for field in item.child(5)?.all(10) {
            let action = Message::parse(&field.value)?;
            if let Some(asset) = native_media::read_media(&action)? {
                media.push(asset);
            } else {
                warnings.push(format!(
                    "Playlist item '{}' has a non-media cue action retained in the original tree.",
                    item.text(2)
                ));
            }
        }
    }
    if item.field(6).is_some() || item.field(8).is_some() {
        warnings.push(format!("Playlist item '{}' has Planning Center/placeholder metadata retained in the original tree.",item.text(2)));
    }
    if item.field(3).is_some() && item.child(3)?.all(2).next().is_some() {
        warnings.push(format!("Playlist header '{}': actions remain in the original native tree and are not executed by the section projection.",item.text(2)));
    }
    Ok(NativePlaylistItem {
        id: id(item, 1)?,
        name: item.text(2),
        presentation_path: presentation
            .as_ref()
            .map(|p| p.child(1))
            .transpose()?
            .map(|u| native_media::url_path(&u)),
        arrangement: presentation
            .as_ref()
            .map(|p| p.child(2))
            .transpose()?
            .map(|u| u.text(1))
            .filter(|s| !s.is_empty()),
        media,
        header: item.field(3).is_some(),
        header_color: if item.field(3).is_some() {
            Some(crate::color_field(&item.child(3)?, 1, [82, 111, 131, 255])?)
        } else {
            None
        },
        placeholder: item.field(8).is_some(),
        hidden: item.uint(9) != 0,
    })
}
#[derive(Default)]
struct PlaylistCounts {
    nodes: usize,
    items: usize,
}

fn parse_node(
    node: &Message,
    depth: usize,
    count: &mut PlaylistCounts,
    warnings: &mut Vec<String>,
) -> Result<NativePlaylistNode> {
    count.nodes += 1;
    if depth > 32 || count.nodes > 4096 {
        return Err(CompatError::Malformed("playlist tree limit".into()));
    }
    let mut items = vec![];
    for field in node.child(13)?.all(1) {
        count.items += 1;
        if count.items > 65_536 {
            return Err(CompatError::Malformed("playlist item limit".into()));
        }
        items.push(parse_item(&Message::parse(&field.value)?, warnings)?);
    }
    for field in node.all(8) {
        count.items += 1;
        if count.items > 65_536 {
            return Err(CompatError::Malformed("playlist item limit".into()));
        }
        let cue = Message::parse(&field.value)?;
        let mut item = Message::default();
        item.set_child(1, &cue.child(1)?);
        item.set_text(2, &cue.text(2));
        item.set_child(5, &cue);
        items.push(parse_item(&item, warnings)?);
    }
    let mut children = vec![];
    for field in node.all(9).chain(node.child(12)?.all(1)) {
        children.push(parse_node(
            &Message::parse(&field.value)?,
            depth + 1,
            count,
            warnings,
        )?);
    }
    Ok(NativePlaylistNode {
        id: id(node, 1)?,
        name: node.text(2),
        kind: node.uint(3),
        items,
        children,
    })
}
impl NativePlaylistEdits {
    fn is_empty(&self) -> bool {
        self.node_names.is_empty()
            && self.item_names.is_empty()
            && self.children_order.is_empty()
            && self.items_order.is_empty()
            && self.hidden_items.is_empty()
            && self.presentation_links.is_empty()
    }
    fn check_consumed(&self, consumed: &Self) -> Result<()> {
        fn check<T>(source: &HashMap<String, T>, used: &HashMap<String, T>) -> Result<()> {
            if source.keys().any(|id| !used.contains_key(id)) {
                return Err(CompatError::Unsupported(
                    "playlist edit references an absent or removed identity".into(),
                ));
            }
            Ok(())
        }
        check(&self.node_names, &consumed.node_names)?;
        check(&self.item_names, &consumed.item_names)?;
        check(&self.children_order, &consumed.children_order)?;
        check(&self.items_order, &consumed.items_order)?;
        check(&self.hidden_items, &consumed.hidden_items)?;
        check(&self.presentation_links, &consumed.presentation_links)
    }
}

fn collect_identities(
    node: &NativePlaylistNode,
    nodes: &mut HashSet<String>,
    items: &mut HashSet<String>,
) -> Result<()> {
    if !nodes.insert(node.id.clone()) {
        return Err(CompatError::Unsupported(
            "duplicate playlist node identity".into(),
        ));
    }
    for item in &node.items {
        if !items.insert(item.id.clone()) {
            return Err(CompatError::Unsupported(
                "duplicate playlist item identity".into(),
            ));
        }
    }
    for child in &node.children {
        collect_identities(child, nodes, items)?;
    }
    Ok(())
}

/// Move whole wire fields into their existing slots. Unknown interleaved fields
/// and the raw encoding of every retained child (including noncanonical tags)
/// are preserved. Omitting an identity removes that complete child only.
fn reorder(parent: &mut Message, number: u32, order: &[String]) -> Result<()> {
    let mut entries = HashMap::new();
    for field in parent.all(number) {
        if field.kind != 2 {
            return Err(CompatError::Unsupported(
                "playlist collection has a non-message entry".into(),
            ));
        }
        let identity = id(&Message::parse(&field.value)?, 1)?;
        if entries.insert(identity, field.clone()).is_some() {
            return Err(CompatError::Unsupported(
                "duplicate playlist collection identity".into(),
            ));
        }
    }
    let mut ordered = Vec::with_capacity(order.len());
    for identity in order {
        ordered.push(entries.remove(identity).ok_or_else(|| {
            CompatError::Unsupported(
                "playlist order contains an absent, repeated or reparented identity".into(),
            )
        })?);
    }
    let mut ordered = ordered.into_iter();
    let mut fields = Vec::with_capacity(parent.fields.len());
    for field in &parent.fields {
        if field.number == number {
            if let Some(next) = ordered.next() {
                fields.push(next);
            }
        } else {
            fields.push(field.clone());
        }
    }
    parent.fields = fields;
    Ok(())
}

fn structural_allowed(node: &Message) -> Result<()> {
    let items = node.child(13)?;
    if node.uint(3) > 4
        || node.uint(3) == 3
        || node.field(14).is_some()
        || node.field(15).is_some()
        || items.all(1).any(|f| {
            Message::parse(&f.value)
                .map(|m| m.field(6).is_some() || m.field(8).is_some())
                .unwrap_or(true)
        })
    {
        return Err(CompatError::Unsupported(
            "smart, Planning Center or placeholder playlist structure must be edited in its source application".into(),
        ));
    }
    Ok(())
}

fn set_name(message: &mut Message, name: &str) -> Result<()> {
    if name.len() > 64 * 1024 || name.contains('\0') {
        return Err(CompatError::Unsupported(
            "playlist name is invalid or exceeds 64 KiB".into(),
        ));
    }
    if message.text(2) != name {
        if message.all(2).any(|field| field.kind != 2) {
            return Err(CompatError::Unsupported(
                "playlist name has an unknown wire field".into(),
            ));
        }
        message.set_text(2, name);
    }
    Ok(())
}

fn edit_node(
    node: &mut Message,
    edits: &NativePlaylistEdits,
    consumed: &mut NativePlaylistEdits,
    depth: usize,
) -> Result<()> {
    if depth > 32 {
        return Err(CompatError::Malformed("playlist nesting limit".into()));
    }
    let identity = id(node, 1)?;
    if let Some(name) = edits.node_names.get(&identity) {
        set_name(node, name)?;
        consumed.node_names.insert(identity.clone(), name.clone());
    }
    if let Some(order) = edits.children_order.get(&identity) {
        structural_allowed(node)?;
        let mut array = node.child(12)?;
        if node.field(9).is_some() && array.field(1).is_some() {
            return Err(CompatError::Unsupported(
                "mixed legacy and modern playlist children cannot be reordered".into(),
            ));
        }
        if node.field(9).is_some() {
            reorder(node, 9, order)?;
        } else {
            reorder(&mut array, 1, order)?;
            if node.field(12).is_some() {
                node.set_child(12, &array);
            }
        }
        consumed
            .children_order
            .insert(identity.clone(), order.clone());
    }
    if let Some(order) = edits.items_order.get(&identity) {
        structural_allowed(node)?;
        let mut array = node.child(13)?;
        if node.field(8).is_some() && array.field(1).is_some() {
            return Err(CompatError::Unsupported(
                "mixed legacy cues and modern playlist items cannot be reordered".into(),
            ));
        }
        if node.field(8).is_some() {
            reorder(node, 8, order)?;
        } else {
            reorder(&mut array, 1, order)?;
            if node.field(13).is_some() {
                node.set_child(13, &array);
            }
        }
        consumed.items_order.insert(identity, order.clone());
    }
    for index in 0..node.all(8).count() {
        let mut cue = Message::parse(&node.all(8).nth(index).unwrap().value)?;
        edit_item(&mut cue, true, edits, consumed)?;
        node.replace_occurrence(8, index, cue.encode())?;
    }
    if node.field(13).is_some() {
        let mut array = node.child(13)?;
        for index in 0..array.all(1).count() {
            let mut item = Message::parse(&array.all(1).nth(index).unwrap().value)?;
            edit_item(&mut item, false, edits, consumed)?;
            array.replace_occurrence(1, index, item.encode())?;
        }
        node.set_child(13, &array);
    }
    for index in 0..node.all(9).count() {
        let mut child = Message::parse(&node.all(9).nth(index).unwrap().value)?;
        edit_node(&mut child, edits, consumed, depth + 1)?;
        node.replace_occurrence(9, index, child.encode())?;
    }
    if node.field(12).is_some() {
        let mut array = node.child(12)?;
        for index in 0..array.all(1).count() {
            let mut child = Message::parse(&array.all(1).nth(index).unwrap().value)?;
            edit_node(&mut child, edits, consumed, depth + 1)?;
            array.replace_occurrence(1, index, child.encode())?;
        }
        node.set_child(12, &array);
    }
    Ok(())
}

fn edit_item(
    item: &mut Message,
    legacy: bool,
    edits: &NativePlaylistEdits,
    consumed: &mut NativePlaylistEdits,
) -> Result<()> {
    let identity = id(item, 1)?;
    let changing = edits.item_names.contains_key(&identity)
        || edits.hidden_items.contains_key(&identity)
        || edits.presentation_links.contains_key(&identity);
    if changing && !legacy && (item.field(6).is_some() || item.field(8).is_some()) {
        return Err(CompatError::Unsupported(
            "Planning Center and placeholder item edits are not supported".into(),
        ));
    }
    if let Some(name) = edits.item_names.get(&identity) {
        set_name(item, name)?;
        consumed.item_names.insert(identity.clone(), name.clone());
    }
    if let Some(hidden) = edits.hidden_items.get(&identity) {
        if legacy {
            return Err(CompatError::Unsupported(
                "legacy Cue has no hidden PlaylistItem field".into(),
            ));
        }
        if (item.uint(9) != 0) != *hidden {
            if item.all(9).any(|field| field.kind != 0) {
                return Err(CompatError::Unsupported(
                    "playlist hidden state has an unknown wire field".into(),
                ));
            }
            item.set_uint(9, u64::from(*hidden));
        }
        consumed.hidden_items.insert(identity.clone(), *hidden);
    }
    if let Some(patch) = edits.presentation_links.get(&identity) {
        if legacy
            || item.field(4).is_none()
            || [3, 5, 6, 8].iter().any(|n| item.field(*n).is_some())
        {
            return Err(CompatError::Unsupported(
                "link edits require an existing direct presentation item".into(),
            ));
        }
        let mut presentation = item.child(4)?;
        if let Some(path) = &patch.resource_relative_path {
            if path.is_empty()
                || path.len() > 16 * 1024
                || path
                    .chars()
                    .any(|c| c.is_control() || "\\:*?<>|\"".contains(c))
                || path
                    .split('/')
                    .any(|p| p.is_empty() || p == "." || p == "..")
            {
                return Err(CompatError::Unsupported(
                    "presentation resource path must be a safe relative path using '/' separators"
                        .into(),
                ));
            }
            let mut url = presentation.child(1)?;
            let local = url.child(4)?;
            if url.text(2) != *path
                || local.uint(1) != 12
                || local.text(2) != *path
                || url.field(1).is_some()
                || url.field(5).is_some()
            {
                // A known field number with another wire type is an unknown
                // protobuf field. Replacing it would destroy opaque data.
                for (message, expected) in [
                    (&url, &[(1, 2), (2, 2), (3, 0)][..]),
                    (&local, &[(1, 0), (2, 2)][..]),
                ] {
                    if message.fields.iter().any(|field| {
                        expected
                            .iter()
                            .any(|(number, kind)| field.number == *number && field.kind != *kind)
                    }) {
                        return Err(CompatError::Unsupported(
                            "presentation URL has an unknown storage/root wire field".into(),
                        ));
                    }
                }
                native_media::set_relative_url(&mut url, path)?;
                presentation.set_child(1, &url);
            }
        }
        if let Some(arrangement) = &patch.arrangement {
            if let Some(arrangement) = arrangement
                && uuid::Uuid::parse_str(arrangement).is_err()
            {
                return Err(CompatError::Unsupported(
                    "arrangement reference must be a native UUID".into(),
                ));
            }
            let mut reference = presentation.child(2)?;
            let value = arrangement.as_deref().unwrap_or_default();
            if reference.text(1) != value {
                if reference.all(1).any(|field| field.kind != 2) {
                    return Err(CompatError::Unsupported(
                        "playlist arrangement UUID has an unknown wire field".into(),
                    ));
                }
                reference.set_text(1, value);
                presentation.set_child(2, &reference);
            }
        }
        item.set_child(4, &presentation);
        consumed.presentation_links.insert(identity, patch.clone());
    }
    Ok(())
}

fn cue_identities(node: &Message, depth: usize) -> Result<HashSet<String>> {
    if depth > 32 {
        return Err(CompatError::Malformed("playlist nesting limit".into()));
    }
    let mut result = HashSet::new();
    for field in node.all(8) {
        let identity = Message::parse(&field.value)?.child(1)?.text(1);
        if !identity.is_empty() {
            result.insert(identity);
        }
    }
    for field in node.child(13)?.all(1) {
        let item = Message::parse(&field.value)?;
        if item.field(5).is_some() {
            let identity = item.child(5)?.child(1)?.text(1);
            if !identity.is_empty() {
                result.insert(identity);
            }
        }
    }
    for field in node.all(9).chain(node.child(12)?.all(1)) {
        result.extend(cue_identities(&Message::parse(&field.value)?, depth + 1)?);
    }
    Ok(result)
}

fn check_references(
    node: &Message,
    removed_nodes: &HashSet<String>,
    removed_items: &HashSet<String>,
    depth: usize,
) -> Result<()> {
    if removed_nodes.is_empty() && removed_items.is_empty() {
        return Ok(());
    }
    if depth > 32 {
        return Err(CompatError::Malformed("playlist nesting limit".into()));
    }
    if node.field(14).is_some() || node.field(15).is_some() {
        return Err(CompatError::Unsupported(
            "removing entries while linked smart/Planning Center metadata remains is not supported"
                .into(),
        ));
    }
    fn action(action: &Message, nodes: &HashSet<String>, items: &HashSet<String>) -> Result<()> {
        let reference = action.child(17)?;
        if nodes.contains(&reference.child(1)?.text(1))
            || items.contains(&reference.child(3)?.text(1))
        {
            return Err(CompatError::Unsupported(
                "removing playlist entries would leave a native playlist-item action reference"
                    .into(),
            ));
        }
        Ok(())
    }
    fn cue(cue: &Message, nodes: &HashSet<String>, items: &HashSet<String>) -> Result<()> {
        if items.contains(&cue.child(4)?.text(1)) {
            return Err(CompatError::Unsupported(
                "removing playlist entries would leave a native cue completion reference".into(),
            ));
        }
        for field in cue.all(10) {
            action(&Message::parse(&field.value)?, nodes, items)?;
        }
        Ok(())
    }
    for field in node.all(8) {
        cue(&Message::parse(&field.value)?, removed_nodes, removed_items)?;
    }
    for field in node.child(13)?.all(1) {
        let item = Message::parse(&field.value)?;
        if item.field(5).is_some() {
            cue(&item.child(5)?, removed_nodes, removed_items)?;
        }
        if item.field(3).is_some() {
            for field in item.child(3)?.all(2) {
                action(&Message::parse(&field.value)?, removed_nodes, removed_items)?;
            }
        }
        // These linked objects contain external synchronization state whose
        // references we cannot completely classify. Refuse a destructive edit.
        if item.field(6).is_some() || item.field(8).is_some() {
            return Err(CompatError::Unsupported("removing entries while linked Planning Center/placeholder metadata remains is not supported".into()));
        }
    }
    for field in node.all(9).chain(node.child(12)?.all(1)) {
        check_references(
            &Message::parse(&field.value)?,
            removed_nodes,
            removed_items,
            depth + 1,
        )?;
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    #[test]
    fn thousands_of_items_in_one_list_do_not_consume_the_folder_budget() {
        let mut items = Message::default();
        for n in 0..4100 {
            let mut item = Message::default();
            item.set_child(1, &crate::uuid(&format!("item-{n}")));
            items.push(1, 2, item.encode());
        }
        let mut node = Message::default();
        node.set_child(1, &crate::uuid("root"));
        node.set_child(13, &items);
        let mut doc = Message::default();
        doc.set_uint(2, 1);
        doc.set_child(3, &node);
        let parsed = ProPlaylistDocument::parse(&doc.encode()).unwrap();
        assert_eq!(parsed.root().items.len(), 4100);
    }

    pub(crate) fn document(media: &MediaAsset) -> Vec<u8> {
        let mut cue = Message::default();
        cue.set_child(1, &crate::uuid("cue-id"));
        cue.set_text(2, "Photo");
        cue.push(10, 2, crate::native_media::new_action(media).encode());
        let mut item = Message::default();
        item.set_child(1, &crate::uuid("item-id"));
        item.set_text(2, "Photo");
        item.set_child(5, &cue);
        let mut items = Message::default();
        items.push(1, 2, item.encode());
        let mut child = Message::default();
        child.set_child(1, &crate::uuid("playlist-id"));
        child.set_text(2, "Sunday");
        child.set_child(13, &items);
        child.push(901, 2, vec![255, 0, 1]);
        let mut children = Message::default();
        children.push(1, 2, child.encode());
        children.push(902, 0, vec![0x81, 0]);
        let mut root = Message::default();
        root.set_child(1, &crate::uuid("root-id"));
        root.set_uint(3, 4);
        root.set_child(12, &children);
        let mut document = Message::default();
        document.set_uint(2, 2);
        document.set_child(3, &root);
        document.push(903, 2, vec![255, 1, 0]);
        document.encode()
    }
    #[test]
    fn header_color_uses_proto3_defaults_and_original_header_bytes_survive_export() {
        let asset = MediaAsset {
            markers: Vec::new(),
            presentation: Default::default(),
            id: "media".into(),
            name: "Photo".into(),
            path: "photo.png".into(),
            kind: presenter_core::MediaKind::Image,
            looping: false,
            muted: false,
        };
        let mut envelope = Message::parse(&document(&asset)).unwrap();
        let mut root = envelope.child(3).unwrap();
        let mut children = root.child(12).unwrap();
        let mut child = children.child(1).unwrap();
        let mut color = Message::default();
        color.set_float(1, 0.25);
        color.set_float(4, 1.0);
        let mut payload = Message::default();
        payload.set_child(1, &color);
        payload.push(999, 2, vec![255, 0, 1]);
        let mut header = Message::default();
        header.set_child(1, &crate::uuid("header-id"));
        header.set_text(2, "Music");
        header.set_child(3, &payload);
        let mut items = Message::default();
        items.push(1, 2, header.encode());
        for item in child.child(13).unwrap().all(1) {
            items.push(1, 2, item.value.clone());
        }
        child.set_child(13, &items);
        children.set_child(1, &child);
        root.set_child(12, &children);
        envelope.set_child(3, &root);
        let raw = envelope.encode();
        let parsed = ProPlaylistDocument::parse(&raw).unwrap();
        assert_eq!(
            parsed.root().children[0].items[0].header_color,
            Some([64, 0, 0, 255])
        );
        assert_eq!(
            parsed
                .export_edited(&NativePlaylistEdits::default())
                .unwrap(),
            raw
        );
        let edited = parsed
            .export_renamed(&HashMap::from([("playlist-id".into(), "Renamed".into())]))
            .unwrap();
        let items = Message::parse(&edited)
            .unwrap()
            .child(3)
            .unwrap()
            .child(12)
            .unwrap()
            .child(1)
            .unwrap()
            .child(13)
            .unwrap();
        let result = Message::parse(&items.all(1).next().unwrap().value).unwrap();
        assert_eq!(result.child(3).unwrap().encode(), payload.encode());
    }
    #[test]
    fn playlist_tree_media_and_lossless_rename() {
        let media = MediaAsset {
            markers: Vec::new(),
            presentation: Default::default(),
            id: "media-id".into(),
            name: "Photo".into(),
            path: r"C:\old\Media\Assets\photo.png".into(),
            kind: presenter_core::MediaKind::Image,
            looping: false,
            muted: false,
        };
        let raw = document(&media);
        let doc = ProPlaylistDocument::parse(&raw).unwrap();
        assert_eq!(doc.root().children[0].items[0].media[0].name, "photo.png");
        assert_eq!(doc.export_renamed(&HashMap::new()).unwrap(), raw);
        let out = doc
            .export_renamed(&HashMap::from([(
                "playlist-id".into(),
                "Воскресенье".into(),
            )]))
            .unwrap();
        assert_eq!(
            ProPlaylistDocument::parse(&out).unwrap().root().children[0].name,
            "Воскресенье"
        );
        let a = Message::parse(&raw).unwrap();
        let b = Message::parse(&out).unwrap();
        assert_eq!(a.field(903).unwrap().raw, b.field(903).unwrap().raw);
        let a = a.child(3).unwrap().child(12).unwrap();
        let b = b.child(3).unwrap().child(12).unwrap();
        assert_eq!(a.field(902).unwrap().raw, b.field(902).unwrap().raw);
        assert_eq!(
            a.child(1).unwrap().field(901).unwrap().raw,
            b.child(1).unwrap().field(901).unwrap().raw
        );
        assert!(
            doc.export_renamed(&HashMap::from([("absent".into(), "x".into())]))
                .is_err()
        );
    }

    fn named(identity: &str, name: &str) -> Message {
        let mut message = Message::default();
        message.set_child(1, &crate::uuid(identity));
        message.set_text(2, name);
        message.push(901, 0, vec![0x81, 0]); // deliberately noncanonical unknown
        message
    }
    fn presentation_item(identity: &str) -> Message {
        let mut item = named(identity, identity);
        let mut url = Message::default();
        url.set_text(2, "old.pro");
        let mut local = Message::default();
        local.set_uint(1, 12);
        local.set_text(2, "old.pro");
        local.push(902, 2, vec![255, 0]);
        url.set_child(4, &local);
        url.push(903, 0, vec![0x81, 0]);
        let mut reference = Message::default();
        reference.set_child(1, &url);
        let mut arrangement = crate::uuid("b6dd9dfe-0c65-4f76-bb3e-2ce9f7649508");
        arrangement.push(904, 2, vec![255, 1]);
        reference.set_child(2, &arrangement);
        reference.push(905, 2, vec![255, 2]);
        item.set_child(4, &reference);
        item
    }
    fn editable_tree(legacy: bool) -> Vec<u8> {
        let mut first = named("first", "First");
        let mut items = Message::default();
        for identity in ["a", "b", "c"] {
            let item = if legacy {
                named(identity, identity)
            } else {
                presentation_item(identity)
            };
            if legacy {
                first.push(8, 2, item.encode());
            } else {
                items.push(1, 2, item.encode());
                items.push(906, 2, vec![255]);
            }
        }
        if !legacy {
            first.set_child(13, &items);
        }
        let second = named("second", "Second");
        let mut children = Message::default();
        children.push(1, 2, first.encode());
        children.push(907, 0, vec![0x81, 0]);
        children.push(1, 2, second.encode());
        let mut root = named("root", "Root");
        root.set_uint(3, 4);
        root.set_child(12, &children);
        let mut document = Message::default();
        document.set_uint(2, 1);
        document.set_child(3, &root);
        document.push(908, 0, vec![0x81, 0]);
        document.encode()
    }
    fn wire_node(bytes: &[u8], node_id: &str) -> Message {
        fn find(node: Message, node_id: &str) -> Option<Message> {
            if id(&node, 1).unwrap() == node_id {
                return Some(node);
            }
            for field in node.all(9).chain(node.child(12).unwrap().all(1)) {
                if let Some(result) = find(Message::parse(&field.value).unwrap(), node_id) {
                    return Some(result);
                }
            }
            None
        }
        find(Message::parse(bytes).unwrap().child(3).unwrap(), node_id).unwrap()
    }

    #[test]
    fn modern_reorder_remove_preserves_whole_retained_fields_and_unknowns() {
        let raw = editable_tree(false);
        let document = ProPlaylistDocument::parse(&raw).unwrap();
        let no_op = NativePlaylistEdits {
            node_names: HashMap::from([("first".into(), "First".into())]),
            item_names: HashMap::from([("a".into(), "a".into())]),
            children_order: HashMap::from([("root".into(), vec!["first".into(), "second".into()])]),
            items_order: HashMap::from([(
                "first".into(),
                vec!["a".into(), "b".into(), "c".into()],
            )]),
            hidden_items: HashMap::from([("a".into(), false)]),
            ..Default::default()
        };
        assert_eq!(document.export_edited(&no_op).unwrap(), raw);
        let edits = NativePlaylistEdits {
            children_order: HashMap::from([("root".into(), vec!["second".into(), "first".into()])]),
            items_order: HashMap::from([("first".into(), vec!["c".into(), "a".into()])]),
            ..Default::default()
        };
        let out = document.export_edited(&edits).unwrap();
        let parsed = ProPlaylistDocument::parse(&out).unwrap();
        assert_eq!(parsed.root.children[0].id, "second");
        assert_eq!(
            parsed.root.children[1]
                .items
                .iter()
                .map(|i| i.id.as_str())
                .collect::<Vec<_>>(),
            ["c", "a"]
        );
        let before = wire_node(&raw, "first").child(13).unwrap();
        let after = wire_node(&out, "first").child(13).unwrap();
        assert_eq!(
            before.all(1).nth(2).unwrap().raw,
            after.all(1).next().unwrap().raw
        );
        assert_eq!(
            before.all(1).next().unwrap().raw,
            after.all(1).nth(1).unwrap().raw
        );
        assert_eq!(
            before.all(906).map(|f| &f.raw).collect::<Vec<_>>(),
            after.all(906).map(|f| &f.raw).collect::<Vec<_>>()
        );
        assert_eq!(
            wire_node(&raw, "second").encode(),
            wire_node(&out, "second").encode()
        );
        assert_eq!(
            Message::parse(&raw).unwrap().field(908).unwrap().raw,
            Message::parse(&out).unwrap().field(908).unwrap().raw
        );
        assert_eq!(
            wire_node(&raw, "root")
                .child(12)
                .unwrap()
                .field(907)
                .unwrap()
                .raw,
            wire_node(&out, "root")
                .child(12)
                .unwrap()
                .field(907)
                .unwrap()
                .raw
        );
        let empty = NativePlaylistEdits {
            children_order: HashMap::from([("root".into(), vec![])]),
            ..Default::default()
        };
        let out = document.export_edited(&empty).unwrap();
        assert!(
            ProPlaylistDocument::parse(&out)
                .unwrap()
                .root
                .children
                .is_empty()
        );
        assert!(
            wire_node(&out, "root")
                .child(12)
                .unwrap()
                .field(907)
                .is_some()
        );
    }

    #[test]
    fn legacy_children_and_cues_reorder_without_conversion() {
        let mut envelope = Message::parse(&editable_tree(true)).unwrap();
        let mut root = envelope.child(3).unwrap();
        let array = root.child(12).unwrap();
        root.clear(12);
        for field in array.all(1) {
            root.push(9, 2, field.value.clone());
        }
        envelope.set_child(3, &root);
        let document = ProPlaylistDocument::parse(&envelope.encode()).unwrap();
        let edits = NativePlaylistEdits {
            children_order: HashMap::from([("root".into(), vec!["first".into()])]),
            items_order: HashMap::from([("first".into(), vec!["b".into(), "a".into()])]),
            item_names: HashMap::from([("b".into(), "Пауза".into())]),
            ..Default::default()
        };
        let out = document.export_edited(&edits).unwrap();
        let first = wire_node(&out, "first");
        assert!(first.field(13).is_none());
        assert!(wire_node(&out, "root").field(12).is_none());
        let parsed = ProPlaylistDocument::parse(&out).unwrap();
        assert_eq!(parsed.root.children.len(), 1);
        assert_eq!(parsed.root.children[0].items[0].name, "Пауза");
        let mut edits = NativePlaylistEdits::default();
        edits.hidden_items.insert("a".into(), true);
        assert!(document.export_edited(&edits).is_err());
    }

    #[test]
    fn presentation_link_and_arrangement_patch_preserve_nested_unknowns() {
        let raw = editable_tree(false);
        let document = ProPlaylistDocument::parse(&raw).unwrap();
        let edits = NativePlaylistEdits {
            item_names: HashMap::from([("a".into(), "Название".into())]),
            hidden_items: HashMap::from([("a".into(), true)]),
            presentation_links: HashMap::from([(
                "a".into(),
                NativePresentationLinkEdit {
                    resource_relative_path: Some("Presentations/Песня.pro".into()),
                    arrangement: Some(None),
                },
            )]),
            ..Default::default()
        };
        let out = document.export_edited(&edits).unwrap();
        let parsed = ProPlaylistDocument::parse(&out).unwrap();
        let item = &parsed.root.children[0].items[0];
        assert_eq!(
            item.presentation_path.as_deref(),
            Some("Presentations/Песня.pro")
        );
        assert!(item.hidden);
        assert!(item.arrangement.is_none());
        assert_eq!(item.name, "Название");
        let before = wire_node(&raw, "first")
            .child(13)
            .unwrap()
            .all(1)
            .next()
            .unwrap()
            .value
            .clone();
        let after = wire_node(&out, "first")
            .child(13)
            .unwrap()
            .all(1)
            .next()
            .unwrap()
            .value
            .clone();
        let before = Message::parse(&before).unwrap().child(4).unwrap();
        let after = Message::parse(&after).unwrap().child(4).unwrap();
        for (message_a, message_b, field) in [
            (before.clone(), after.clone(), 905),
            (before.child(2).unwrap(), after.child(2).unwrap(), 904),
            (before.child(1).unwrap(), after.child(1).unwrap(), 903),
            (
                before.child(1).unwrap().child(4).unwrap(),
                after.child(1).unwrap().child(4).unwrap(),
                902,
            ),
        ] {
            assert_eq!(
                message_a.field(field).unwrap().raw,
                message_b.field(field).unwrap().raw
            );
        }
        let no_op = NativePlaylistEdits {
            presentation_links: HashMap::from([(
                "a".into(),
                NativePresentationLinkEdit {
                    resource_relative_path: Some("Presentations/Песня.pro".into()),
                    arrangement: Some(None),
                },
            )]),
            ..Default::default()
        };
        assert_eq!(parsed.export_edited(&no_op).unwrap(), out);
    }

    #[test]
    fn dangling_completion_and_playlist_action_references_are_refused() {
        for action_reference in [false, true] {
            let mut envelope = Message::parse(&editable_tree(true)).unwrap();
            let mut root = envelope.child(3).unwrap();
            let mut array = root.child(12).unwrap();
            let mut first = Message::parse(&array.all(1).next().unwrap().value).unwrap();
            let mut cue = Message::parse(&first.all(8).next().unwrap().value).unwrap();
            if action_reference {
                let mut reference = Message::default();
                reference.set_child(1, &crate::uuid("second"));
                let mut action = Message::default();
                action.set_child(17, &reference);
                cue.push(10, 2, action.encode());
            } else {
                cue.set_child(4, &crate::uuid("b"));
            }
            first.replace_occurrence(8, 0, cue.encode()).unwrap();
            array.replace_occurrence(1, 0, first.encode()).unwrap();
            root.set_child(12, &array);
            envelope.set_child(3, &root);
            let document = ProPlaylistDocument::parse(&envelope.encode()).unwrap();
            let edits = if action_reference {
                NativePlaylistEdits {
                    children_order: HashMap::from([("root".into(), vec!["first".into()])]),
                    ..Default::default()
                }
            } else {
                NativePlaylistEdits {
                    items_order: HashMap::from([("first".into(), vec!["a".into(), "c".into()])]),
                    ..Default::default()
                }
            };
            let error = document.export_edited(&edits).unwrap_err().to_string();
            assert!(error.contains("reference"), "{error}");
        }
    }

    #[test]
    fn modern_inner_cue_and_auxiliary_header_references_guard_removals() {
        for auxiliary in [false, true] {
            let mut envelope = Message::parse(&editable_tree(false)).unwrap();
            let mut root = envelope.child(3).unwrap();
            let mut children = root.child(12).unwrap();
            let mut first = Message::parse(&children.all(1).next().unwrap().value).unwrap();
            let mut items = first.child(13).unwrap();
            if auxiliary {
                let mut reference = Message::default();
                reference.set_child(3, &crate::uuid("b"));
                let mut action = Message::default();
                action.set_child(17, &reference);
                let mut header = Message::default();
                header.push(2, 2, action.encode());
                let mut item = named("aux-header", "Header");
                item.set_child(3, &header);
                let mut array = Message::default();
                array.push(1, 2, item.encode());
                let mut auxiliary = named("aux", "Live video");
                auxiliary.set_child(13, &array);
                envelope.set_child(5, &auxiliary);
            } else {
                for (index, identity) in [(0, "cue-a"), (1, "cue-b")] {
                    let mut item = Message::parse(&items.all(1).nth(index).unwrap().value).unwrap();
                    item.clear(4);
                    let mut cue = named(identity, identity);
                    if index == 0 {
                        cue.set_child(4, &crate::uuid("cue-b"));
                    }
                    item.set_child(5, &cue);
                    items.replace_occurrence(1, index, item.encode()).unwrap();
                }
            }
            first.set_child(13, &items);
            children.replace_occurrence(1, 0, first.encode()).unwrap();
            root.set_child(12, &children);
            envelope.set_child(3, &root);
            let document = ProPlaylistDocument::parse(&envelope.encode()).unwrap();
            let edits = NativePlaylistEdits {
                items_order: HashMap::from([("first".into(), vec!["a".into(), "c".into()])]),
                ..Default::default()
            };
            let error = document.export_edited(&edits).unwrap_err().to_string();
            assert!(error.contains("reference"), "{error}");
        }
    }

    #[test]
    fn presentation_relocation_refuses_opaque_volume_or_wrong_wire_data() {
        for wrong_wire in [false, true] {
            let mut envelope = Message::parse(&editable_tree(false)).unwrap();
            let mut root = envelope.child(3).unwrap();
            let mut children = root.child(12).unwrap();
            let mut first = Message::parse(&children.all(1).next().unwrap().value).unwrap();
            let mut items = first.child(13).unwrap();
            let mut item = Message::parse(&items.all(1).next().unwrap().value).unwrap();
            let mut presentation = item.child(4).unwrap();
            let mut url = presentation.child(1).unwrap();
            if wrong_wire {
                let mut local = url.child(4).unwrap();
                local.set_text(1, "future-root");
                url.set_child(4, &local);
            } else {
                let mut volume = Message::default();
                volume.push(999, 2, vec![255]);
                url.set_child(5, &volume);
            }
            presentation.set_child(1, &url);
            item.set_child(4, &presentation);
            items.replace_occurrence(1, 0, item.encode()).unwrap();
            first.set_child(13, &items);
            children.replace_occurrence(1, 0, first.encode()).unwrap();
            root.set_child(12, &children);
            envelope.set_child(3, &root);
            let raw = envelope.encode();
            let document = ProPlaylistDocument::parse(&raw).unwrap();
            let edits = NativePlaylistEdits {
                presentation_links: HashMap::from([(
                    "a".into(),
                    NativePresentationLinkEdit {
                        resource_relative_path: Some("new.pro".into()),
                        ..Default::default()
                    },
                )]),
                ..Default::default()
            };
            assert!(document.export_edited(&edits).is_err());
            assert_eq!(document.original_bytes(), raw);
        }
    }

    #[test]
    fn ambiguous_and_unsafe_edits_refuse_without_mutating_source() {
        let raw = editable_tree(false);
        let document = ProPlaylistDocument::parse(&raw).unwrap();
        for order in [vec!["a", "a"], vec!["second"], vec!["absent"]] {
            let edits = NativePlaylistEdits {
                items_order: HashMap::from([(
                    "first".into(),
                    order.into_iter().map(String::from).collect(),
                )]),
                ..Default::default()
            };
            assert!(document.export_edited(&edits).is_err());
        }
        let edits = NativePlaylistEdits {
            children_order: HashMap::from([("root".into(), vec!["second".into()])]),
            item_names: HashMap::from([("a".into(), "Lost edit".into())]),
            ..Default::default()
        };
        assert!(document.export_edited(&edits).is_err());
        for path in [
            "",
            "../escape.pro",
            "/absolute.pro",
            "C:/absolute.pro",
            "foo\\bar.pro",
            "foo/./bar.pro",
            "foo//bar.pro",
        ] {
            let edits = NativePlaylistEdits {
                presentation_links: HashMap::from([(
                    "a".into(),
                    NativePresentationLinkEdit {
                        resource_relative_path: Some(path.into()),
                        ..Default::default()
                    },
                )]),
                ..Default::default()
            };
            assert!(document.export_edited(&edits).is_err(), "{path}");
        }
        let edits = NativePlaylistEdits {
            presentation_links: HashMap::from([(
                "a".into(),
                NativePresentationLinkEdit {
                    arrangement: Some(Some("invalid".into())),
                    ..Default::default()
                },
            )]),
            ..Default::default()
        };
        assert!(document.export_edited(&edits).is_err());
        assert_eq!(document.original_bytes(), raw);
        assert_eq!(
            document
                .export_edited(&NativePlaylistEdits::default())
                .unwrap(),
            raw
        );
        let mut root = wire_node(&raw, "root");
        let mut children = root.child(12).unwrap();
        let first = children.all(1).next().unwrap().value.clone();
        children.replace_occurrence(1, 1, first).unwrap();
        root.set_child(12, &children);
        let mut envelope = Message::parse(&raw).unwrap();
        envelope.set_child(3, &root);
        let duplicate = ProPlaylistDocument::parse(&envelope.encode()).unwrap();
        assert!(
            duplicate
                .export_renamed(&HashMap::from([("root".into(), "Changed".into())]))
                .is_err()
        );
    }

    #[test]
    fn smart_and_mixed_storage_structure_refused() {
        for mode in [0, 1, 2, 3] {
            let raw = editable_tree(false);
            let mut envelope = Message::parse(&raw).unwrap();
            let mut root = envelope.child(3).unwrap();
            let mut array = root.child(12).unwrap();
            let mut first = Message::parse(&array.all(1).next().unwrap().value).unwrap();
            match mode {
                0 => first.set_uint(3, 3),
                1 => first.set_child(15, &Message::default()),
                2 => first.push(8, 2, named("legacy", "Legacy").encode()),
                _ => {
                    let mut items = first.child(13).unwrap();
                    let mut placeholder = named("placeholder", "Linked");
                    placeholder.set_child(8, &Message::default());
                    items.push(1, 2, placeholder.encode());
                    first.set_child(13, &items);
                }
            }
            array.replace_occurrence(1, 0, first.encode()).unwrap();
            root.set_child(12, &array);
            envelope.set_child(3, &root);
            let document = ProPlaylistDocument::parse(&envelope.encode()).unwrap();
            let edits = NativePlaylistEdits {
                items_order: HashMap::from([("first".into(), vec!["a".into()])]),
                ..Default::default()
            };
            assert!(document.export_edited(&edits).is_err(), "mode {mode}");
        }
    }

    #[test]
    #[ignore = "requires the user's private copied Windows workspace"]
    fn supplied_native_playlist_trees_reorder_remove_and_preserve_entry_bytes() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../reference/windows/workspace/ProPresenter/Playlists");
        for name in ["Library", "Media"] {
            let raw = std::fs::read(base.join(name)).unwrap();
            let document = ProPlaylistDocument::parse(&raw).unwrap();
            assert_eq!(
                document
                    .export_edited(&NativePlaylistEdits::default())
                    .unwrap(),
                raw
            );
            let root = document.root();
            assert_eq!(root.children.len(), 2);
            let mut edits = NativePlaylistEdits::default();
            edits.children_order.insert(
                root.id.clone(),
                root.children.iter().rev().map(|n| n.id.clone()).collect(),
            );
            for child in &root.children {
                if !child.items.is_empty() {
                    edits.items_order.insert(
                        child.id.clone(),
                        child
                            .items
                            .iter()
                            .rev()
                            .skip(1)
                            .map(|i| i.id.clone())
                            .collect(),
                    );
                }
            }
            let out = document.export_edited(&edits).unwrap();
            let parsed = ProPlaylistDocument::parse(&out).unwrap();
            assert_eq!(parsed.root.children[0].id, root.children[1].id);
            for child in &parsed.root.children {
                let original = wire_node(&raw, &child.id).child(13).unwrap();
                let edited = wire_node(&out, &child.id).child(13).unwrap();
                let original_entries: Vec<_> = original.all(1).collect();
                let expected = original_entries
                    .into_iter()
                    .rev()
                    .skip(1)
                    .map(|f| f.raw.clone())
                    .collect::<Vec<_>>();
                let actual = edited.all(1).map(|f| f.raw.clone()).collect::<Vec<_>>();
                assert_eq!(actual, expected);
            }
            let edits = NativePlaylistEdits {
                children_order: HashMap::from([(
                    root.id.clone(),
                    vec![root.children[1].id.clone()],
                )]),
                ..Default::default()
            };
            let out = document.export_edited(&edits).unwrap();
            assert_eq!(
                ProPlaylistDocument::parse(&out)
                    .unwrap()
                    .root
                    .children
                    .len(),
                1
            );
            assert_eq!(
                wire_node(&out, &root.children[1].id).encode(),
                wire_node(&raw, &root.children[1].id).encode()
            );
        }
    }
}
