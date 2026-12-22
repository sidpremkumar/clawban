//! Chat messages: read into blocks, tables and links, and drawn.

mod app_link;
mod auto_link;
mod blocks;
mod inline;
mod link_index;
mod media;
mod scan;
mod table;
mod urls;

#[cfg(test)]
mod tests;

pub use app_link::{AppLink, AppPlace, split_footer};
pub use auto_link::auto_link;
pub use blocks::{Block, ListItem, Marker, parse_blocks};
pub use inline::{Inline, InlineLink, Style};
pub use link_index::{LinkIndex, LinkedCard, LinkedPullRequest};
pub use media::{
    Media, MediaKind, Piece, Source, image_source, may_contain_media, split_media, video_source,
};
pub use table::{Alignment, Part, Segment, Table, column_widths, segments, split_tables};
pub use urls::{PullRequestUrl, linear_issue, short_label};
