//! Grouping rules shared by the Albums and Songs pages (`GetCurrentGrouping` and friends).
//!
//! Both pages group the same library snapshot in slightly different ways, and the differences are the interesting
//! part:
//!
//! | Sort | Albums page | Songs page |
//! |---|---|---|
//! | `Title` | character bucket of the album name, every label emitted | character bucket of the song name, every label emitted |
//! | `Artist` | group by the album's display artist, unknown artist first | group by the song's main artist, unknown artist first |
//! | `Year` | descending numeric, unknown last | descending numeric, unknown last |
//! | `DateAdded` | descending by calendar day, unknown last | same |
//! | `Album` | — | group by album name, unknown album first |
//!
//! The output is [`ListGrouping`]s in display order, including empty groups for the character buckets, because the
//! jump list needs a constant set of headers. [`sync_observable_groups`](crate::helpers::grouping::sync_observable_groups)
//! then applies them without resetting the list.
//!
//! # Culture
//!
//! Upstream sorts with `StringComparer.CurrentCulture`. The port compares case-folded strings with the original
//! spelling as the tie-break, which is the same approximation the library keys use.

use std::cmp::Ordering;
use std::sync::Arc;

use crate::helpers::grouping::ListGrouping;
use crate::helpers::media_grouping::{OTHER_GROUP_SYMBOL, character_group_label, character_group_labels};
use crate::models::MusicLibrary;
use crate::time::DateTimeOffset;
use crate::view_models::{AlbumViewModel, ArtistViewModel, MediaViewModel};

/// The album/artist/song grouping a page shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageGrouping {
    /// Character buckets by name.
    Default,
    /// Group by album (songs page only).
    Album,
    /// Group by artist.
    Artist,
    /// Descending release year.
    Year,
    /// Descending date added.
    DateAdded,
}

/// Compares two display names case-insensitively, tie-breaking on the original spelling.
#[must_use]
pub fn compare_names(left: &str, right: &str) -> Ordering {
    left.to_lowercase()
        .cmp(&right.to_lowercase())
        .then_with(|| left.cmp(right))
}

/// Groups albums (`AlbumsPageViewModel.GetCurrentGrouping`).
#[must_use]
pub fn album_groups(
    music: &MusicLibrary<MediaViewModel, AlbumViewModel, ArtistViewModel>,
    albums: &[Arc<AlbumViewModel>],
    grouping: PageGrouping,
) -> Vec<ListGrouping<String, Arc<AlbumViewModel>>> {
    match grouping {
        PageGrouping::Artist => {
            let unknown = music.unknown_artist().name();
            let mut groups: Vec<(String, Vec<Arc<AlbumViewModel>>)> = Vec::new();
            for album in albums {
                let name = album.artist_name().to_string();
                match groups.iter_mut().find(|(key, _)| *key == name) {
                    Some((_, items)) => items.push(Arc::clone(album)),
                    None => groups.push((name, vec![Arc::clone(album)])),
                }
            }
            groups.sort_by(|(left, _), (right, _)| compare_names(left, right));
            if let Some(index) = groups.iter().position(|(key, _)| key == unknown) {
                let first = groups.remove(index);
                groups.insert(0, first);
            }
            groups
                .into_iter()
                .map(|(key, items)| ListGrouping::with_items(key, items))
                .collect()
        }
        PageGrouping::Year => {
            let mut groups: Vec<(String, Vec<Arc<AlbumViewModel>>)> = Vec::new();
            for album in albums {
                let key = album
                    .year()
                    .map_or_else(|| OTHER_GROUP_SYMBOL.to_string(), |year| year.to_string());
                match groups.iter_mut().find(|(candidate, _)| *candidate == key) {
                    Some((_, items)) => items.push(Arc::clone(album)),
                    None => groups.push((key, vec![Arc::clone(album)])),
                }
            }
            groups.sort_by(|(left, _), (right, _)| {
                let left_value = numeric_key(left);
                let right_value = numeric_key(right);
                right_value
                    .cmp(&left_value)
                    .then_with(|| compare_names(left, right))
            });
            groups
                .into_iter()
                .map(|(key, items)| ListGrouping::with_items(key, items))
                .collect()
        }
        PageGrouping::DateAdded => {
            let mut groups: Vec<(String, DateTimeOffset, Vec<Arc<AlbumViewModel>>)> = Vec::new();
            for album in albums {
                let date = album.date_added();
                let label = date_label(date);
                match groups.iter_mut().find(|(candidate, _, _)| *candidate == label) {
                    Some((_, _, items)) => items.push(Arc::clone(album)),
                    None => groups.push((label, date, vec![Arc::clone(album)])),
                }
            }
            groups.sort_by(|(_, left, _), (_, right, _)| right.cmp(left));
            groups
                .into_iter()
                .map(|(key, _, items)| ListGrouping::with_items(key, items))
                .collect()
        }
        PageGrouping::Album | PageGrouping::Default => {
            let unknown = music.unknown_album();
            let mut buckets: Vec<(String, Vec<Arc<AlbumViewModel>>)> = Vec::new();
            let mut sorted = albums.to_vec();
            sorted.sort_by(|left, right| compare_names(left.name(), right.name()));
            for album in sorted {
                let label = if Arc::ptr_eq(&album, unknown) {
                    OTHER_GROUP_SYMBOL
                } else {
                    character_group_label(album.name())
                };
                match buckets.iter_mut().find(|(key, _)| key == label) {
                    Some((_, items)) => items.push(album),
                    None => buckets.push((label.to_string(), vec![album])),
                }
            }
            character_group_labels()
                .into_iter()
                .map(|label| {
                    let items = buckets
                        .iter()
                        .find(|(key, _)| key == label)
                        .map(|(_, items)| items.clone())
                        .unwrap_or_default();
                    ListGrouping::with_items(label.to_string(), items)
                })
                .collect()
        }
    }
}

/// Groups songs (`SongsPageViewModel.GetCurrentGrouping`).
#[must_use]
pub fn song_groups(
    music: &MusicLibrary<MediaViewModel, AlbumViewModel, ArtistViewModel>,
    songs: &[Arc<MediaViewModel>],
    grouping: PageGrouping,
) -> Vec<ListGrouping<String, Arc<MediaViewModel>>> {
    match grouping {
        PageGrouping::Album => {
            let unknown = music.unknown_album().name().to_string();
            let mut groups: Vec<(String, Vec<Arc<MediaViewModel>>)> = Vec::new();
            for song in songs {
                let name = song
                    .album()
                    .map_or_else(|| unknown.clone(), |album| album.name().to_string());
                match groups.iter_mut().find(|(key, _)| *key == name) {
                    Some((_, items)) => items.push(Arc::clone(song)),
                    None => groups.push((name, vec![Arc::clone(song)])),
                }
            }
            groups.sort_by(|(left, _), (right, _)| compare_names(left, right));
            if let Some(index) = groups.iter().position(|(key, _)| *key == unknown) {
                let first = groups.remove(index);
                groups.insert(0, first);
            }
            groups
                .into_iter()
                .map(|(key, items)| ListGrouping::with_items(key, items))
                .collect()
        }
        PageGrouping::Artist => {
            let unknown = music.unknown_artist().name().to_string();
            let mut groups: Vec<(String, Vec<Arc<MediaViewModel>>)> = Vec::new();
            for song in songs {
                let name = song
                    .main_artist()
                    .map_or_else(|| unknown.clone(), |artist| artist.name().to_string());
                match groups.iter_mut().find(|(key, _)| *key == name) {
                    Some((_, items)) => items.push(Arc::clone(song)),
                    None => groups.push((name, vec![Arc::clone(song)])),
                }
            }
            groups.sort_by(|(left, _), (right, _)| compare_names(left, right));
            if let Some(index) = groups.iter().position(|(key, _)| *key == unknown) {
                let first = groups.remove(index);
                groups.insert(0, first);
            }
            groups
                .into_iter()
                .map(|(key, items)| ListGrouping::with_items(key, items))
                .collect()
        }
        PageGrouping::Year => {
            let mut groups: Vec<(String, Vec<Arc<MediaViewModel>>)> = Vec::new();
            for song in songs {
                let year = song.media_info().music_properties.year;
                let key = if year > 0 {
                    year.to_string()
                } else {
                    OTHER_GROUP_SYMBOL.to_string()
                };
                match groups.iter_mut().find(|(candidate, _)| *candidate == key) {
                    Some((_, items)) => items.push(Arc::clone(song)),
                    None => groups.push((key, vec![Arc::clone(song)])),
                }
            }
            groups.sort_by(|(left, _), (right, _)| {
                numeric_key(right)
                    .cmp(&numeric_key(left))
                    .then_with(|| compare_names(left, right))
            });
            groups
                .into_iter()
                .map(|(key, items)| ListGrouping::with_items(key, items))
                .collect()
        }
        PageGrouping::DateAdded => {
            let mut groups: Vec<(String, DateTimeOffset, Vec<Arc<MediaViewModel>>)> = Vec::new();
            for song in songs {
                let date = song.date_added();
                let label = date_label(date);
                match groups.iter_mut().find(|(candidate, _, _)| *candidate == label) {
                    Some((_, _, items)) => items.push(Arc::clone(song)),
                    None => groups.push((label, date, vec![Arc::clone(song)])),
                }
            }
            groups.sort_by(|(_, left, _), (_, right, _)| right.cmp(left));
            groups
                .into_iter()
                .map(|(key, _, items)| ListGrouping::with_items(key, items))
                .collect()
        }
        PageGrouping::Default => {
            let mut buckets: Vec<(String, Vec<Arc<MediaViewModel>>)> = Vec::new();
            for song in songs {
                let label = character_group_label(song.name());
                match buckets.iter_mut().find(|(key, _)| key == label) {
                    Some((_, items)) => items.push(Arc::clone(song)),
                    None => buckets.push((label.to_string(), vec![Arc::clone(song)])),
                }
            }
            character_group_labels()
                .into_iter()
                .map(|label| {
                    let items = buckets
                        .iter()
                        .find(|(key, _)| key == label)
                        .map(|(_, items)| items.clone())
                        .unwrap_or_default();
                    ListGrouping::with_items(label.to_string(), items)
                })
                .collect()
        }
    }
}

/// The calendar-day label for a date added, or the catch-all label for the default value.
#[must_use]
pub fn date_label(date: DateTimeOffset) -> String {
    if date == DateTimeOffset::MIN {
        return OTHER_GROUP_SYMBOL.to_string();
    }
    let (year, month, day, _, _, _, _) = date.to_parts();
    // `ToString("d", en-US)`: the short date pattern.
    format!("{month}/{day}/{year}")
}

fn numeric_key(label: &str) -> u64 {
    if label == OTHER_GROUP_SYMBOL {
        return 0;
    }
    label.parse().unwrap_or(0)
}
