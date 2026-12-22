use crate::markdown::{AppLink, AppPlace, split_footer};

const BOARD: &str = "11111111-2222-3333-4444-555555555555";
const OTHER: &str = "AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE";

fn split(text: &str) -> (&str, Option<AppLink>) {
    split_footer(text, Some(BOARD))
}

fn footer(link: &AppLink) -> String {
    format!("[Open in Clawban]({})", link.url())
}

#[test]
fn dropped_when_the_text_links_there_already() {
    let inbox = AppLink::new(AppPlace::Inbox, BOARD);
    let said = format!("Answer in the [inbox]({}).", inbox.url());
    let text = format!("{said}\n\n{}", footer(&inbox));
    assert_eq!(split(&text), (said.as_str(), None));
}

#[test]
fn dropped_when_it_leads_to_this_chat() {
    for place in [AppPlace::Captain, AppPlace::Board] {
        let text = format!("Done.\n\n{}", footer(&AppLink::new(place, BOARD)));
        assert_eq!(split(&text), ("Done.", None));
    }
}

#[test]
fn otherwise_becomes_a_button() {
    for (place, id) in [
        (AppPlace::Inbox, BOARD),
        (AppPlace::Card, OTHER),
        (AppPlace::Board, OTHER),
    ] {
        let link = AppLink::new(place, id);
        let text = format!("Done.\n\n{}\n", footer(&link));
        assert_eq!(split(&text), ("Done.", Some(link)));
    }
}

#[test]
fn other_text_is_untouched() {
    let link = footer(&AppLink::new(AppPlace::Inbox, BOARD));
    let sentence = format!("It's waiting: {link}");
    let above = format!("{link}\n\nMore.");
    for text in ["Done.", &link, &sentence, &above] {
        assert_eq!(split(text), (text, None));
    }
}

#[test]
fn an_app_link_reads_back_as_it_was_written() {
    use AppPlace::{AgentChat, Board, Captain, Card, Inbox, Mission};
    for place in [Board, Captain, Inbox, Card, AgentChat, Mission] {
        let link = AppLink::new(place, OTHER);
        assert_eq!(AppLink::parse(&link.url()), Some(link));
    }
    let canvas = AppLink::parse(&format!("clawban://canvas/{BOARD}/plan"));
    assert_eq!(canvas, Some(AppLink::new(Board, BOARD)));
    for text in [
        "clawban://board/nope",
        "https://board/x",
        "clawban://what/x",
    ] {
        assert_eq!(AppLink::parse(text), None);
    }
}
