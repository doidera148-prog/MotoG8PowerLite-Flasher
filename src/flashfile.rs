//! Bounded, read-only extraction of metadata from Motorola-style flashfile XML.
//!
//! The XML vocabulary is treated as untrusted input. This module only inventories
//! recognized metadata attributes; it never interprets or executes command strings.

use quick_xml::events::{BytesStart, Event};
use quick_xml::reader::Reader;
use std::str;

const MAX_XML_BYTES: usize = 4 * 1024 * 1024;
const MAX_XML_EVENTS: usize = 50_000;
const MAX_XML_DEPTH: usize = 64;
const MAX_ATTRIBUTES_PER_ELEMENT: usize = 64;
const MAX_METADATA_VALUE_BYTES: usize = 4 * 1024;
const MAX_REFERENCES: usize = 4_096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlashfileReference {
    pub element: String,
    pub operation: Option<String>,
    pub partition: Option<String>,
    /// Untrusted archive-relative reference. Never use this directly as an output path.
    pub file: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FlashfileManifest {
    pub root_element: Option<String>,
    pub element_count: usize,
    pub references: Vec<FlashfileReference>,
    pub partitions: Vec<String>,
    pub referenced_files: Vec<String>,
    pub operations: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FlashfileParseError {
    XmlTooLarge,
    TooManyEvents,
    NestingTooDeep,
    TooManyAttributes,
    TooManyReferences,
    MalformedXml,
    UnsupportedDoctype,
    InvalidUtf8,
    MultipleRootElements,
    MissingRootElement,
    UnbalancedElements,
    MetadataValueTooLarge,
    UnsafeFileReference,
}

fn decode_name(bytes: &[u8]) -> Result<String, FlashfileParseError> {
    let value = str::from_utf8(bytes).map_err(|_| FlashfileParseError::InvalidUtf8)?;
    Ok(value.to_owned())
}

fn normalize_attribute_name(name: &[u8]) -> Result<String, FlashfileParseError> {
    let name = str::from_utf8(name).map_err(|_| FlashfileParseError::InvalidUtf8)?;
    Ok(name.to_ascii_lowercase())
}

fn validate_metadata_value(value: &str) -> Result<(), FlashfileParseError> {
    if value.len() > MAX_METADATA_VALUE_BYTES {
        return Err(FlashfileParseError::MetadataValueTooLarge);
    }
    if value.contains('\0') {
        return Err(FlashfileParseError::UnsafeFileReference);
    }
    Ok(())
}

fn validate_file_reference(value: &str) -> Result<(), FlashfileParseError> {
    validate_metadata_value(value)?;
    let normalized = value.replace('\\', "/");
    if normalized.starts_with('/')
        || normalized
            .split('/')
            .any(|component| component == "..")
        || normalized
            .split('/')
            .next()
            .is_some_and(|component| component.contains(':'))
        || value.contains('\\')
    {
        return Err(FlashfileParseError::UnsafeFileReference);
    }
    Ok(())
}

fn push_unique(values: &mut Vec<String>, value: &str) {
    if !values.iter().any(|existing| existing == value) {
        values.push(value.to_owned());
    }
}

fn collect_element(
    element: &BytesStart<'_>,
    decoder: quick_xml::encoding::Decoder,
    manifest: &mut FlashfileManifest,
    is_root: bool,
) -> Result<(), FlashfileParseError> {
    let name = decode_name(element.name().as_ref())?;
    if is_root {
        if manifest.root_element.is_some() {
            return Err(FlashfileParseError::MultipleRootElements);
        }
        manifest.root_element = Some(name.clone());
    }

    manifest.element_count = manifest
        .element_count
        .checked_add(1)
        .ok_or(FlashfileParseError::TooManyEvents)?;

    let mut operation = None;
    let mut partition = None;
    let mut file = None;
    let mut attribute_count = 0_usize;

    for attribute in element.attributes().with_checks(true) {
        let attribute = attribute.map_err(|_| FlashfileParseError::MalformedXml)?;
        attribute_count += 1;
        if attribute_count > MAX_ATTRIBUTES_PER_ELEMENT {
            return Err(FlashfileParseError::TooManyAttributes);
        }

        let key = normalize_attribute_name(attribute.key.as_ref())?;
        let value = attribute
            .decode_and_unescape_value(decoder)
            .map_err(|_| FlashfileParseError::MalformedXml)?
            .into_owned();
        validate_metadata_value(&value)?;

        match key.as_str() {
            "operation" | "op" | "action" if operation.is_none() => {
                operation = Some(value);
            }
            "partition" | "partitionname" | "part" if partition.is_none() => {
                partition = Some(value);
            }
            "filename" | "file" | "src" | "image" | "path" if file.is_none() => {
                validate_file_reference(&value)?;
                file = Some(value);
            }
            _ => {}
        }
    }

    if let Some(value) = operation.as_deref() {
        push_unique(&mut manifest.operations, value);
    }
    if let Some(value) = partition.as_deref() {
        push_unique(&mut manifest.partitions, value);
    }
    if let Some(value) = file.as_deref() {
        push_unique(&mut manifest.referenced_files, value);
    }

    if operation.is_some() || partition.is_some() || file.is_some() {
        if manifest.references.len() >= MAX_REFERENCES {
            return Err(FlashfileParseError::TooManyReferences);
        }
        manifest.references.push(FlashfileReference {
            element: name,
            operation,
            partition,
            file,
        });
    }

    Ok(())
}

/// Parse a bounded XML document and inventory known firmware metadata attributes.
///
/// This is a conservative, schema-agnostic parser. It does not claim that every
/// Motorola package uses these aliases, and it does not establish compatibility,
/// package authenticity, or authorization to flash.
pub fn parse_flashfile_xml(input: &[u8]) -> Result<FlashfileManifest, FlashfileParseError> {
    if input.len() > MAX_XML_BYTES {
        return Err(FlashfileParseError::XmlTooLarge);
    }

    let mut reader = Reader::from_reader(input);
    reader.config_mut().trim_text(true);
    reader.config_mut().check_end_names = true;

    let mut manifest = FlashfileManifest::default();
    let mut buffer = Vec::new();
    let mut depth = 0_usize;
    let mut event_count = 0_usize;

    loop {
        let event = reader
            .read_event_into(&mut buffer)
            .map_err(|_| FlashfileParseError::MalformedXml)?;
        event_count += 1;
        if event_count > MAX_XML_EVENTS {
            return Err(FlashfileParseError::TooManyEvents);
        }

        match event {
            Event::Start(element) => {
                if depth == 0 && manifest.root_element.is_some() {
                    return Err(FlashfileParseError::MultipleRootElements);
                }
                collect_element(&element, reader.decoder(), &mut manifest, depth == 0)?;
                depth += 1;
                if depth > MAX_XML_DEPTH {
                    return Err(FlashfileParseError::NestingTooDeep);
                }
            }
            Event::Empty(element) => {
                if depth == 0 && manifest.root_element.is_some() {
                    return Err(FlashfileParseError::MultipleRootElements);
                }
                collect_element(&element, reader.decoder(), &mut manifest, depth == 0)?;
            }
            Event::End(_) => {
                depth = depth
                    .checked_sub(1)
                    .ok_or(FlashfileParseError::UnbalancedElements)?;
            }
            Event::DocType(_) => return Err(FlashfileParseError::UnsupportedDoctype),
            Event::Eof => break,
            _ => {}
        }

        buffer.clear();
    }

    if manifest.root_element.is_none() {
        return Err(FlashfileParseError::MissingRootElement);
    }
    if depth != 0 {
        return Err(FlashfileParseError::UnbalancedElements);
    }

    Ok(manifest)
}

#[cfg(test)]
mod tests {
    use super::{parse_flashfile_xml, FlashfileParseError};

    #[test]
    fn extracts_known_attributes_without_interpreting_commands() {
        let xml = br#"<flashing><step operation="flash" partition="boot" filename="images/boot.img"/><step op="erase" part="cache"/></flashing>"#;
        let report = parse_flashfile_xml(xml).expect("valid XML");
        assert_eq!(report.root_element.as_deref(), Some("flashing"));
        assert_eq!(report.element_count, 3);
        assert_eq!(report.partitions, ["boot", "cache"]);
        assert_eq!(report.referenced_files, ["images/boot.img"]);
        assert_eq!(report.operations, ["flash", "erase"]);
        assert_eq!(report.references.len(), 2);
    }

    #[test]
    fn accepts_empty_document_child_and_case_insensitive_attribute_names() {
        let xml = br#"<FlashFile><step FILE="boot.img" PARTITION="boot" ACTION="flash"/></FlashFile>"#;
        let report = parse_flashfile_xml(xml).expect("valid XML");
        assert_eq!(report.referenced_files, ["boot.img"]);
        assert_eq!(report.partitions, ["boot"]);
        assert_eq!(report.operations, ["flash"]);
    }

    #[test]
    fn rejects_malformed_xml() {
        assert_eq!(
            parse_flashfile_xml(b"<flashfile><step></flashfile>"),
            Err(FlashfileParseError::MalformedXml)
        );
    }

    #[test]
    fn rejects_doctype_declarations() {
        let xml = b"<!DOCTYPE flashfile [<!ENTITY x SYSTEM 'file:///etc/passwd'>]><flashfile/>";
        assert_eq!(
            parse_flashfile_xml(xml),
            Err(FlashfileParseError::UnsupportedDoctype)
        );
    }

    #[test]
    fn rejects_unsafe_file_references() {
        for value in [
            "../boot.img",
            "images/../../boot.img",
            "/tmp/boot.img",
            "C:/boot.img",
            "images\\boot.img",
        ] {
            let xml = format!(r#"<flashfile><step filename="{value}"/></flashfile>"#);
            assert_eq!(
                parse_flashfile_xml(xml.as_bytes()),
                Err(FlashfileParseError::UnsafeFileReference),
                "unsafe file reference should be rejected: {value}"
            );
        }
    }

    #[test]
    fn rejects_excessive_nesting() {
        let mut xml = String::new();
        for _ in 0..65 {
            xml.push_str("<n>");
        }
        for _ in 0..65 {
            xml.push_str("</n>");
        }
        assert_eq!(
            parse_flashfile_xml(xml.as_bytes()),
            Err(FlashfileParseError::NestingTooDeep)
        );
    }

    #[test]
    fn rejects_oversized_xml() {
        let xml = vec![b' '; 4 * 1024 * 1024 + 1];
        assert_eq!(
            parse_flashfile_xml(&xml),
            Err(FlashfileParseError::XmlTooLarge)
        );
    }
}
