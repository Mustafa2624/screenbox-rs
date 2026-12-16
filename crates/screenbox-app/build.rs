//! Build script: extract the Windows app manifest into `resources/manifest.json` and a typed Rust module.
//!
//! `resources/Package.appxmanifest` is a verbatim copy of `Screenbox/Package.appxmanifest` from upstream. The
//! extraction exists because the manifest is the authoritative list of file types Screenbox claims: P8-B2 turns it
//! into `MimeType=` entries for `screenbox.desktop`, and P2-B2 cross-checks it against `FilesHelpers`.
//!
//! Two outputs, from one parse so they cannot disagree:
//!
//! * `resources/manifest.json` — committed, consumed by packaging scripts and reviewable in a diff.
//! * `$OUT_DIR/manifest_generated.rs` — typed tables for the binary, so the runtime needs no JSON parser.
//!
//! Only `en-US` is shipped, so display names are resolved against the `ManifestResources.resw` keys the manifest
//! references; the key itself is preserved so a future locale can translate it.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;

use quick_xml::XmlVersion;
use quick_xml::events::Event;

fn main() {
    if let Err(err) = run() {
        eprintln!("screenbox-app build error: {err}");
        std::process::exit(1);
    }
}

/// One `<uap:FileType>` entry.
struct FileType {
    extension: String,
    content_type: Option<String>,
}

/// One `<uap:FileTypeAssociation>` entry.
struct Association {
    name: String,
    display_key: Option<String>,
    logo: Option<String>,
    file_types: Vec<FileType>,
}

/// Everything extracted from the manifest.
#[derive(Default)]
struct Manifest {
    identity_name: String,
    identity_publisher: String,
    identity_version: String,
    properties_display_name: String,
    publisher_display_name: String,
    store_logo: String,
    visual_display_name: String,
    description_key: Option<String>,
    square_150_logo: String,
    square_44_logo: String,
    background_color: String,
    wide_310_logo: Option<String>,
    small_tile_logo: Option<String>,
    large_tile_logo: Option<String>,
    tile_short_name: Option<String>,
    splash_screen: Option<String>,
    capabilities: Vec<String>,
    associations: Vec<Association>,
}

fn run() -> Result<(), String> {
    let manifest_dir =
        PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").map_err(|_| "CARGO_MANIFEST_DIR is not set")?);
    let source = manifest_dir.join("resources/Package.appxmanifest");
    println!("cargo:rerun-if-changed=resources/Package.appxmanifest");
    println!("cargo:rerun-if-changed=build.rs");

    let text =
        std::fs::read_to_string(&source).map_err(|err| format!("cannot read {}: {err}", source.display()))?;
    let manifest = parse(&text)?;
    validate(&manifest)?;

    let json = render_json(&manifest);
    let json_path = manifest_dir.join("resources/manifest.json");
    write_if_changed(&json_path, &json)?;

    let code = render_rust(&manifest)?;
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").map_err(|_| "OUT_DIR is not set")?);
    write_if_changed(&out_dir.join("manifest_generated.rs"), &code)?;
    Ok(())
}

/// Write only when the content differs, so a no-op build does not dirty the tree.
fn write_if_changed(path: &std::path::Path, content: &str) -> Result<(), String> {
    if let Ok(existing) = std::fs::read_to_string(path)
        && existing == content
    {
        return Ok(());
    }
    std::fs::write(path, content).map_err(|err| format!("cannot write {}: {err}", path.display()))
}

fn parse(text: &str) -> Result<Manifest, String> {
    let mut reader = quick_xml::Reader::from_str(text);
    reader.config_mut().trim_text(true);

    let mut manifest = Manifest::default();
    // Path of currently open elements, local names only, e.g. ["Package", "Applications", "Application"].
    let mut stack: Vec<String> = Vec::new();
    // Association being built, and the file type currently being read.
    let mut association: Option<Association> = None;
    let mut file_type: Option<FileType> = None;

    loop {
        let event = reader
            .read_event()
            .map_err(|err| format!("malformed manifest XML: {err}"))?;
        match event {
            Event::Start(start) => {
                let name = local_name(start.local_name().as_ref());
                match name.as_str() {
                    "Identity" => {
                        manifest.identity_name = attribute(&start, b"Name")?.unwrap_or_default();
                        manifest.identity_publisher = attribute(&start, b"Publisher")?.unwrap_or_default();
                        manifest.identity_version = attribute(&start, b"Version")?.unwrap_or_default();
                    }
                    "VisualElements" => {
                        manifest.visual_display_name = attribute(&start, b"DisplayName")?.unwrap_or_default();
                        manifest.square_150_logo =
                            attribute(&start, b"Square150x150Logo")?.unwrap_or_default();
                        manifest.square_44_logo = attribute(&start, b"Square44x44Logo")?.unwrap_or_default();
                        manifest.background_color =
                            attribute(&start, b"BackgroundColor")?.unwrap_or_default();
                        manifest.description_key = attribute(&start, b"Description")?
                            .as_deref()
                            .and_then(resource_key);
                    }
                    "DefaultTile" => {
                        manifest.wide_310_logo = attribute(&start, b"Wide310x150Logo")?;
                        manifest.small_tile_logo = attribute(&start, b"Square71x71Logo")?;
                        manifest.large_tile_logo = attribute(&start, b"Square310x310Logo")?;
                        manifest.tile_short_name = attribute(&start, b"ShortName")?;
                    }
                    "SplashScreen" => {
                        manifest.splash_screen = attribute(&start, b"Image")?;
                    }
                    "Capability" | "DeviceCapability" => {
                        if let Some(name) = attribute(&start, b"Name")? {
                            manifest.capabilities.push(name);
                        }
                    }
                    "FileTypeAssociation" => {
                        association = Some(Association {
                            name: attribute(&start, b"Name")?.unwrap_or_default(),
                            display_key: None,
                            logo: None,
                            file_types: Vec::new(),
                        });
                    }
                    "FileType" => {
                        file_type = Some(FileType {
                            extension: String::new(),
                            content_type: attribute(&start, b"ContentType")?,
                        });
                    }
                    _ => {}
                }
                stack.push(name);
            }
            Event::Empty(start) => {
                // `Package.appxmanifest` writes `<Identity ... />`, `<Capability ... />` and
                // `<uap:SplashScreen ... />` self-closing, so they never emit `Event::Start`.
                let name = local_name(start.local_name().as_ref());
                match name.as_str() {
                    "Identity" => {
                        manifest.identity_name = attribute(&start, b"Name")?.unwrap_or_default();
                        manifest.identity_publisher = attribute(&start, b"Publisher")?.unwrap_or_default();
                        manifest.identity_version = attribute(&start, b"Version")?.unwrap_or_default();
                    }
                    "Capability" | "DeviceCapability" => {
                        if let Some(name) = attribute(&start, b"Name")? {
                            manifest.capabilities.push(name);
                        }
                    }
                    "SplashScreen" => {
                        manifest.splash_screen = attribute(&start, b"Image")?;
                    }
                    _ => {}
                }
            }
            Event::Text(text) => {
                let parent = stack.last().map_or("", String::as_str);
                let decoded = text
                    .decode()
                    .map_err(|err| format!("invalid UTF-8 in <{parent}>: {err}"))?;
                let trimmed = decoded.trim();
                if trimmed.is_empty() {
                    continue;
                }
                match parent {
                    "DisplayName" => match stack.iter().rev().nth(1).map(String::as_str) {
                        // <Properties><DisplayName> vs <uap:FileTypeAssociation><uap:DisplayName>
                        Some("Properties") => manifest.properties_display_name = trimmed.to_string(),
                        _ => {
                            if let Some(association) = association.as_mut() {
                                association.display_key = resource_key(trimmed);
                            }
                        }
                    },
                    "PublisherDisplayName" => {
                        manifest.publisher_display_name = trimmed.to_string();
                    }
                    "Logo" => match stack.iter().rev().nth(1).map(String::as_str) {
                        Some("Properties") => manifest.store_logo = trimmed.to_string(),
                        _ => {
                            if let Some(association) = association.as_mut() {
                                association.logo = Some(trimmed.to_string());
                            }
                        }
                    },
                    "FileType" => {
                        if let Some(file_type) = file_type.as_mut() {
                            file_type.extension = trimmed.to_string();
                        }
                    }
                    _ => {}
                }
            }
            Event::End(end) => {
                let name = local_name(end.local_name().as_ref());
                match name.as_str() {
                    "FileType" => {
                        if let (Some(association), Some(file_type)) = (association.as_mut(), file_type.take())
                        {
                            association.file_types.push(file_type);
                        }
                    }
                    "FileTypeAssociation" => {
                        if let Some(association) = association.take() {
                            manifest.associations.push(association);
                        }
                    }
                    _ => {}
                }
                stack.pop();
            }
            Event::Eof => break,
            _ => {}
        }
    }

    if !stack.is_empty() {
        return Err(format!(
            "unbalanced manifest XML, still inside <{}>",
            stack.join("><")
        ));
    }
    Ok(manifest)
}

/// Reject a manifest that would silently produce an incomplete association list.
fn validate(manifest: &Manifest) -> Result<(), String> {
    if manifest.associations.is_empty() {
        return Err("no <uap:FileTypeAssociation> entries found".to_string());
    }
    let mut seen_extensions: BTreeMap<&str, &str> = BTreeMap::new();
    for association in &manifest.associations {
        if association.name.is_empty() {
            return Err("an association has no Name attribute".to_string());
        }
        if association.file_types.is_empty() {
            return Err(format!("association {} has no file types", association.name));
        }
        for file_type in &association.file_types {
            if !file_type.extension.starts_with('.') {
                return Err(format!(
                    "association {} has extension {:?} without a leading dot",
                    association.name, file_type.extension
                ));
            }
            if let Some(previous) = seen_extensions.insert(&file_type.extension, &association.name) {
                return Err(format!(
                    "extension {} is claimed by both {} and {}",
                    file_type.extension, previous, association.name
                ));
            }
        }
    }
    Ok(())
}

/// Strip the `ms-resource:` prefix from a resource reference, e.g. `ms-resource:ManifestResources/Foo` -> `Foo`.
fn resource_key(value: &str) -> Option<String> {
    let rest = value.strip_prefix("ms-resource:")?;
    let key = rest.rsplit('/').next()?;
    if key.is_empty() {
        None
    } else {
        Some(key.to_string())
    }
}

/// Whether an association is audio, video or a playlist.
///
/// The content type is authoritative when present. Four extensions have no content type (`.ape`, `.nist`, `.vob`,
/// `.wtv`), so the association's icon is used instead — upstream's own signal for how the type is presented.
fn media_kind(file_type: &FileType, logo: Option<&str>) -> &'static str {
    if let Some(content_type) = &file_type.content_type {
        if content_type.starts_with("audio/") {
            return "audio";
        }
        if content_type.starts_with("video/") {
            return "video";
        }
        if content_type.contains("mpegurl") || content_type.contains("m3u") {
            return "playlist";
        }
    }
    match logo.unwrap_or_default() {
        logo if logo.contains("AudioFileAssociation") || logo.contains("Audiobook") => "audio",
        logo if logo.contains("PlaylistFileAssociation") => "playlist",
        _ => "video",
    }
}

/// MIME type for a file type: the manifest's content type, else a port-supplied fallback.
///
/// The fallbacks are **not** upstream data. Upstream omits `ContentType` for these four because Windows resolves
/// the type from the registry; a Linux desktop file has to name one, so the widely used IANA/`x-` names are used.
fn mime_type(file_type: &FileType) -> &str {
    if let Some(content_type) = &file_type.content_type {
        return content_type;
    }
    match file_type.extension.as_str() {
        ".ape" => "audio/x-ape",
        ".nist" => "audio/x-nist",
        ".vob" => "video/mpeg",
        ".wtv" => "video/x-ms-wtv",
        other => unreachable!("no MIME fallback for {other}"),
    }
}

fn render_json(manifest: &Manifest) -> String {
    let mut out = String::with_capacity(16 * 1024);
    out.push_str("{\n");
    out.push_str("  \"$comment\": \"@generated by crates/screenbox-app/build.rs from resources/Package.appxmanifest (upstream commit e267e222) - do not edit.\",\n");
    out.push_str("  \"schema_version\": 1,\n");

    let _ = writeln!(out, "  \"identity\": {{");
    let _ = writeln!(out, "    \"name\": {},", quote(&manifest.identity_name));
    let _ = writeln!(out, "    \"publisher\": {},", quote(&manifest.identity_publisher));
    let _ = writeln!(out, "    \"version\": {}", quote(&manifest.identity_version));
    out.push_str("  },\n");

    let _ = writeln!(out, "  \"properties\": {{");
    let _ = writeln!(
        out,
        "    \"display_name\": {},",
        quote(&manifest.properties_display_name)
    );
    let _ = writeln!(
        out,
        "    \"publisher_display_name\": {},",
        quote(&manifest.publisher_display_name)
    );
    let _ = writeln!(out, "    \"logo\": {},", quote(&manifest.store_logo));
    let _ = writeln!(
        out,
        "    \"store_display_name_key\": {}",
        quote("FriendlyAppDisplayName")
    );
    out.push_str("  },\n");

    let _ = writeln!(out, "  \"application\": {{");
    let _ = writeln!(out, "    \"id\": {} ,", quote("App"));
    let _ = writeln!(out, "    \"entry_point\": {},", quote("Screenbox.App"));
    let _ = writeln!(out, "    \"supports_multiple_instances\": true,");
    let _ = writeln!(
        out,
        "    \"visual_display_name\": {},",
        quote(&manifest.visual_display_name)
    );
    let _ = writeln!(
        out,
        "    \"description_key\": {},",
        quote(manifest.description_key.as_deref().unwrap_or(""))
    );
    let _ = writeln!(
        out,
        "    \"square_150_logo\": {},",
        quote(&manifest.square_150_logo)
    );
    let _ = writeln!(
        out,
        "    \"square_44_logo\": {},",
        quote(&manifest.square_44_logo)
    );
    let _ = writeln!(
        out,
        "    \"background_color\": {},",
        quote(&manifest.background_color)
    );
    let _ = writeln!(out, "    \"tile\": {{");
    let _ = writeln!(
        out,
        "      \"wide_310x150_logo\": {},",
        quote(manifest.wide_310_logo.as_deref().unwrap_or(""))
    );
    let _ = writeln!(
        out,
        "      \"square_71x71_logo\": {},",
        quote(manifest.small_tile_logo.as_deref().unwrap_or(""))
    );
    let _ = writeln!(
        out,
        "      \"square_310x310_logo\": {},",
        quote(manifest.large_tile_logo.as_deref().unwrap_or(""))
    );
    let _ = writeln!(
        out,
        "      \"short_name\": {}",
        quote(manifest.tile_short_name.as_deref().unwrap_or(""))
    );
    out.push_str("    },\n");
    let _ = writeln!(
        out,
        "    \"splash_screen\": {}",
        quote(manifest.splash_screen.as_deref().unwrap_or(""))
    );
    out.push_str("  },\n");

    out.push_str("  \"capabilities\": [");
    for (index, capability) in manifest.capabilities.iter().enumerate() {
        if index > 0 {
            out.push_str(", ");
        }
        out.push_str(&quote(capability));
    }
    out.push_str("],\n");

    let _ = writeln!(out, "  \"associations\": [");
    for (index, association) in manifest.associations.iter().enumerate() {
        let _ = writeln!(out, "    {{");
        let _ = writeln!(out, "      \"name\": {},", quote(&association.name));
        let _ = writeln!(
            out,
            "      \"display_name_key\": {},",
            quote(association.display_key.as_deref().unwrap_or(""))
        );
        let _ = writeln!(
            out,
            "      \"logo\": {},",
            quote(association.logo.as_deref().unwrap_or(""))
        );
        let _ = writeln!(
            out,
            "      \"media_kind\": {},",
            quote(media_kind(
                &association.file_types[0],
                association.logo.as_deref()
            ))
        );
        out.push_str("      \"file_types\": [\n");
        for (position, file_type) in association.file_types.iter().enumerate() {
            let comma = if position + 1 == association.file_types.len() {
                ""
            } else {
                ","
            };
            let _ = writeln!(
                out,
                "        {{ \"extension\": {}, \"content_type\": {}, \"mime\": {} }}{comma}",
                quote(&file_type.extension),
                quote(file_type.content_type.as_deref().unwrap_or("")),
                quote(mime_type(file_type))
            );
        }
        out.push_str("      ]\n");
        out.push_str(if index + 1 == manifest.associations.len() {
            "    }\n"
        } else {
            "    },\n"
        });
    }
    out.push_str("  ],\n");

    // Flat, sorted extension -> MIME map: exactly what a .desktop MimeType= line needs.
    let mut extensions: Vec<(&str, &str, &str)> = Vec::new();
    for association in &manifest.associations {
        for file_type in &association.file_types {
            extensions.push((&file_type.extension, mime_type(file_type), &association.name));
        }
    }
    extensions.sort_unstable_by_key(|(extension, _, _)| *extension);

    out.push_str("  \"extensions\": [\n");
    for (index, (extension, mime, association)) in extensions.iter().enumerate() {
        let comma = if index + 1 == extensions.len() { "" } else { "," };
        let _ = writeln!(
            out,
            "    {{ \"extension\": {}, \"mime\": {}, \"association\": {} }}{comma}",
            quote(extension),
            quote(mime),
            quote(association)
        );
    }
    out.push_str("  ],\n");

    let mut mime_types: Vec<&str> = extensions.iter().map(|(_, mime, _)| *mime).collect();
    mime_types.sort_unstable();
    mime_types.dedup();
    out.push_str("  \"mime_types\": [");
    for (index, mime) in mime_types.iter().enumerate() {
        if index > 0 {
            out.push_str(", ");
        }
        out.push_str(&quote(mime));
    }
    out.push_str("]\n}\n");

    out
}

fn render_rust(manifest: &Manifest) -> Result<String, String> {
    let mut out = String::with_capacity(16 * 1024);
    out.push_str(
        "// @generated by crates/screenbox-app/build.rs from resources/Package.appxmanifest - do not edit.\n\
         \n\
         /// One `uap:FileTypeAssociation`.\n\
         pub struct GeneratedAssociation {\n\
         \x20   pub name: &'static str,\n\
         \x20   /// `ManifestResources.resw` key for the localized display name.\n\
         \x20   pub display_name_key: &'static str,\n\
         \x20   /// \"audio\", \"video\" or \"playlist\".\n\
         \x20   pub media_kind: &'static str,\n\
         \x20   /// `(extension, mime)` pairs, extension including the leading dot.\n\
         \x20   pub file_types: &'static [(&'static str, &'static str)],\n\
         }\n\n\
         /// App identity as declared in the manifest.\n\
         pub struct GeneratedAppInfo {\n\
         \x20   pub identity_name: &'static str,\n\
         \x20   pub display_name_key: &'static str,\n\
         \x20   pub short_name_key: &'static str,\n\
         \x20   pub description_key: &'static str,\n\
         }\n\n",
    );

    let _ = writeln!(
        out,
        "pub const APP_INFO: GeneratedAppInfo = GeneratedAppInfo {{\n\
         \x20   identity_name: {},\n\
         \x20   display_name_key: {},\n\
         \x20   short_name_key: {},\n\
         \x20   description_key: {},\n\
         }};\n",
        quote(&manifest.identity_name),
        quote("FriendlyAppDisplayName"),
        quote("AppShortName"),
        quote(manifest.description_key.as_deref().unwrap_or("AppDescription"))
    );

    let _ = writeln!(
        out,
        "/// The {} file-type associations declared by the manifest, in manifest order.\n\
         pub const ASSOCIATIONS: &[GeneratedAssociation] = &[",
        manifest.associations.len()
    );
    for association in &manifest.associations {
        let _ = writeln!(out, "    GeneratedAssociation {{");
        let _ = writeln!(out, "        name: {},", quote(&association.name));
        let _ = writeln!(
            out,
            "        display_name_key: {},",
            quote(association.display_key.as_deref().unwrap_or(""))
        );
        let _ = writeln!(
            out,
            "        media_kind: {},",
            quote(media_kind(
                &association.file_types[0],
                association.logo.as_deref()
            ))
        );
        out.push_str("        file_types: &[\n");
        for file_type in &association.file_types {
            let _ = writeln!(
                out,
                "            ({}, {}),",
                quote(&file_type.extension),
                quote(mime_type(file_type))
            );
        }
        out.push_str("        ],\n    },\n");
    }
    out.push_str("];\n\n");

    // Flat sorted extension list for O(log n) lookups and for generating desktop files.
    let mut extensions: Vec<(&str, &str, &str)> = Vec::new();
    for association in &manifest.associations {
        for file_type in &association.file_types {
            extensions.push((&file_type.extension, mime_type(file_type), &association.name));
        }
    }
    extensions.sort_unstable_by_key(|(extension, _, _)| *extension);
    let _ = writeln!(
        out,
        "/// Every claimed extension, sorted, with its MIME type and owning association.\n\
         pub const EXTENSIONS: &[(&str, &str, &str)] = &["
    );
    for (extension, mime, association) in &extensions {
        let _ = writeln!(
            out,
            "    ({}, {}, {}),",
            quote(extension),
            quote(mime),
            quote(association)
        );
    }
    out.push_str("];\n");

    Ok(out)
}

fn local_name(name: &[u8]) -> String {
    // Strip an `uap:`/`desktop4:` style prefix; the manifest uses prefixes but we match on local names.
    let text = String::from_utf8_lossy(name);
    match text.rsplit_once(':') {
        Some((_, local)) => local.to_string(),
        None => text.into_owned(),
    }
}

fn attribute(start: &quick_xml::events::BytesStart<'_>, name: &[u8]) -> Result<Option<String>, String> {
    for attribute in start.attributes() {
        let attribute = attribute.map_err(|err| format!("malformed attribute: {err}"))?;
        if attribute.key.local_name().as_ref() == name {
            let value = attribute
                .normalized_value(XmlVersion::Implicit1_0)
                .map_err(|err| format!("malformed attribute value: {err}"))?;
            return Ok(Some(value.into_owned()));
        }
    }
    Ok(None)
}

/// JSON string literal with the minimal escaping a manifest needs.
fn quote(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
