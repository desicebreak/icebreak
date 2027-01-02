//! How many posts are new in a forum, which its row in the sidebar counts.

use super::*;

/// The listed forums of `server` with new posts, by room id, and how many, as
/// Discord's web client counts them: active, made since the forum was last
/// read, and neither joined nor opened.
pub(super) fn new_posts(server: &MarkedServer) -> Vec<(String, u64)> {
    let mut forums: Vec<(MarkedChannel<'_>, u64)> = server
        .text_channels()
        .filter(|channel| channel.forum.is_some() && channel.marks.access != Access::Hidden)
        .map(|channel| (channel, 0))
        .collect();
    if forums.is_empty() {
        return Vec::new();
    }
    for post in server.threads() {
        let (Some(details), Some(parent)) = (post.thread.as_deref(), &post.channel.parent) else {
            continue;
        };
        if details.joined || details.archived || post.marks.opened {
            continue;
        }
        let forum = forums.iter_mut().find(|(forum, _)| forum.id == *parent);
        if let Some((forum, new)) = forum
            && post.id.parse::<u64>().unwrap_or_default() > forum.marks.last_read
        {
            *new += 1;
        }
    }
    forums
        .into_iter()
        .filter(|(_, new)| *new > 0)
        .map(|(forum, new)| (room_id(&server.id, &forum.id), new))
        .collect()
}

#[cfg(test)]
mod tests {
    use icebreak_discord_proto::{marked::ServerMarks, ready};
    use serde_json::json;

    use super::*;

    #[test]
    fn a_post_is_new_until_its_forum_is_read_or_it_is_opened() {
        let post = |id: &str, archived: bool| {
            json!({"id": id, "type": 11, "name": "Post", "parent_id": "15", "guild_id": "10",
                   "thread_metadata": {"archived": archived, "locked": false}})
        };
        let mut server = ready::server(&json!({
            "id": "10", "properties": {"name": "Test"},
            "channels": [{"id": "15", "type": 15, "name": "ideas", "position": 0}],
            "threads": [post("100", false), post("201", false), post("202", false),
                        post("203", false), post("204", true), post("205", false)],
        }))
        .unwrap();
        // READY lists only the threads it joined; the rest come as they are
        // made, or with the server once it is open.
        for post in Arc::make_mut(&mut server.threads) {
            let joined = post.id == "203";
            post.thread.as_mut().unwrap().joined = joined;
        }
        let mut marks = ServerMarks::default();
        marks.channel_mut(&server, "15").unwrap().last_read = 150;
        marks.channel_mut(&server, "205").unwrap().opened = true;
        let marked = MarkedServer {
            server: Arc::new(server),
            marks: Arc::new(marks),
        };
        // 201 and 202: not the one read already, joined, archived or opened.
        assert_eq!(new_posts(&marked), [("discord:10:15".to_owned(), 2)]);
    }
}
