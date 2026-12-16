//! Cross-cutting helpers.
//!
//! Upstream `Screenbox.Core/Helpers/` holds converters, extension methods and small utilities. Only the pieces the
//! runtime needs at this layer live here; the rest arrive with the batch that owns them (`CollectionExtensions` in
//! [`crate::collections`], grouping in P2-B5).

mod cancellation;

pub use cancellation::CancellationToken;
