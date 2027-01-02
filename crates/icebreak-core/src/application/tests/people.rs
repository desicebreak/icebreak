//! Members and Invites in a Discord server's settings.

use super::*;
use icebreak_discord_proto::ready::permission;
use icebreak_protocol::chat::{
    GuildSettings, InvitesAction, JoinMethod, ListedMember, MembersAction, MembersFilter,
    MembersOutcome, MembersQuery, RoleMember, ServerInvite, ServerSettingsPage, SettingsSection,
};

const SERVER: &str = "discord:10";

fn open(app: &mut Application, section: SettingsSection) -> Vec<Effect> {
    app.dispatch(Action::Settings(SettingsAction::OpenServerSettings(
        SERVER.into(),
    )));
    app.dispatch(Action::Settings(SettingsAction::ServerSettingsSection(
        section,
    )))
}

fn person(id: &str, name: &str) -> RoleMember {
    RoleMember {
        id: id.into(),
        name: name.into(),
        username: None,
        avatar: format!("https://cdn/{id}.png"),
    }
}

/// A member who joined `joined` milliseconds in.
fn member(id: u64, joined: u64) -> ListedMember {
    ListedMember {
        person: person(&id.to_string(), &format!("member{id}")),
        roles: vec![],
        joined,
        timed_out_until: 0,
        unusual_dms: false,
        spammer: false,
        quarantined: false,
        joined_by: JoinMethod::Invite("abc".into()),
        bot: false,
    }
}

fn members(app: &Application) -> &MembersPage {
    match &app.state.server_settings.as_ref().unwrap().page {
        Some(SettingsPage::Members(page)) => page,
        _ => panic!("Members isn't open"),
    }
}

fn invites(app: &Application) -> &InvitesPage {
    match &app.state.server_settings.as_ref().unwrap().page {
        Some(SettingsPage::Invites(page)) => page,
        _ => panic!("Invites isn't open"),
    }
}

/// What Members asked Discord for, among the avatars it loads.
fn searched(effects: &[Effect]) -> Option<&MembersQuery> {
    effects.iter().find_map(|effect| match effect {
        Effect::Backend(Command::Server(ServerCommand::Members { server, query }))
            if server == SERVER =>
        {
            Some(query)
        }
        _ => None,
    })
}

fn asked(effects: &[Effect]) -> Option<&InvitesAction> {
    match effects {
        [Effect::Backend(Command::Server(ServerCommand::Invites { server, action }))]
            if server == SERVER =>
        {
            Some(action)
        }
        _ => None,
    }
}

/// Members open with `listed`, newest first, of `total`.
fn listing(app: &mut Application, listed: Vec<ListedMember>, total: Option<u64>) {
    open(app, SettingsSection::Members);
    app.apply(Event::Server(ServerEvent::ServerSettingsLoaded {
        server: SERVER.into(),
        section: SettingsSection::Members,
        result: Ok(ServerSettingsPage::Members {
            members: listed,
            total,
            settings: None,
        }),
    }));
}

#[test]
fn members_shows_for_moderators_and_invites_for_manage_server() {
    // Alice's Mods kick and manage roles.
    let app = discord_server();
    assert_eq!(
        app.settings_sections(SERVER),
        [SettingsSection::Members, SettingsSection::Roles]
    );
    let app = discord_server_granting(permission::MANAGE_NICKNAMES);
    assert_eq!(app.settings_sections(SERVER), [SettingsSection::Members]);
    let app = discord_server_granting(permission::MANAGE_GUILD);
    let sections = app.settings_sections(SERVER);
    let at = |section| sections.iter().position(|&known| known == section).unwrap();
    assert!(at(SettingsSection::BoostPerks) < at(SettingsSection::Members));
    assert!(at(SettingsSection::Members) < at(SettingsSection::Invites));
    assert!(at(SettingsSection::Invites) < at(SettingsSection::Safety));
    let mut app = app;
    open(&mut app, SettingsSection::Invites);
    assert!(app.state.server_settings.as_ref().unwrap().immediate());
}

/// Discord's answer to `query`.
fn found(
    app: &mut Application,
    query: MembersQuery,
    result: Result<(Vec<ListedMember>, Option<u64>), String>,
) -> Vec<Effect> {
    app.apply(Event::Server(ServerEvent::MembersFound {
        server: SERVER.into(),
        query,
        result,
    }))
}

fn input(app: &mut Application, input: MemberInput) -> Vec<Effect> {
    app.dispatch(Action::Settings(SettingsAction::Members(input)))
}

/// Members `first` to `first + count`, each joined before the last.
fn joined(first: u64, count: u64) -> Vec<ListedMember> {
    (first..first + count)
        .map(|n| member(1000 + n, 1_000_000 - n))
        .collect()
}

#[test]
fn members_fetch_the_next_chunk_before_the_end_comes_into_view() {
    let mut app = discord_server();
    let chunk = MEMBERS_CHUNK as u64;
    listing(&mut app, joined(0, chunk), Some(600));
    let page = members(&app);
    assert_eq!((page.count(), page.members.len()), (600, MEMBERS_CHUNK));
    assert!(page.more && !page.searched());

    // Far from the end it asks for nothing; near it, once, for what
    // follows its last member.
    assert_eq!(searched(&input(&mut app, MemberInput::View(0..20))), None);
    let next = input(&mut app, MemberInput::View(90..110));
    let query = searched(&next).cloned().expect("the next chunk");
    assert_eq!(query.after, Some((1_000_000 - 249, "1249".into())));
    assert_eq!(
        searched(&input(&mut app, MemberInput::View(95..115))),
        None,
        "one chunk at a time"
    );
    // A member sent twice stays where they were.
    let mut second = joined(chunk, chunk - 1);
    second.insert(0, member(1000, 1_000_000));
    found(&mut app, query, Ok((second, Some(600))));
    let page = members(&app);
    assert_eq!(page.members.len(), 499);
    assert_eq!(page.members[249].person.id, "1249");
    assert_eq!(page.members[250].person.id, "1250");

    // A failure shows, and asks again only when told to.
    let next = input(&mut app, MemberInput::View(480..499));
    let query = searched(&next).cloned().unwrap();
    found(&mut app, query.clone(), Err("no".into()));
    assert!(members(&app).failed.is_some());
    assert_eq!(
        searched(&input(&mut app, MemberInput::View(481..499))),
        None
    );
    let again = input(&mut app, MemberInput::Retry);
    assert_eq!(searched(&again), Some(&query));
    found(&mut app, query, Ok((joined(499, 101), Some(600))));
    let page = members(&app);
    assert_eq!((page.members.len(), page.more), (600, false));

    // Only the members around those in view have their pictures ready.
    input(&mut app, MemberInput::View(300..320));
    assert_eq!(members(&app).around().len(), 68);

    // After a member's change, those listed are asked for again, and the
    // list stays where it was.
    let again = app.members_again();
    let query = searched(&again).cloned().unwrap();
    assert_eq!((query.after.as_ref(), query.chunk()), (None, 750));
    found(&mut app, query, Ok((joined(1, 599), Some(599))));
    let page = members(&app);
    assert_eq!((page.members.len(), page.view.clone()), (599, 300..320));
}

#[test]
fn a_change_deep_in_a_long_list_keeps_what_was_fetched_past_it() {
    let mut app = discord_server();
    let chunk = MEMBERS_CHUNK as u64;
    listing(&mut app, joined(0, chunk), Some(5000));
    for at in 1..6 {
        let end = members(&app).members.len();
        let next = input(&mut app, MemberInput::View(end - 10..end));
        let query = searched(&next).cloned().unwrap();
        found(&mut app, query, Ok((joined(at * chunk, chunk), Some(5000))));
    }
    assert_eq!(members(&app).members.len(), 1500);
    let after = members(&app).after.clone();
    let again = app.members_again();
    let query = searched(&again).cloned().unwrap();
    assert_eq!(query.chunk(), 1000, "as many as Discord sends at once");
    // The first member left: the thousand now reach one further.
    found(&mut app, query, Ok((joined(1, 1000), Some(4999))));
    let page = members(&app);
    assert_eq!((page.members.len(), page.more), (1499, true));
    assert_eq!(page.after, after, "the next chunk follows the last");
    assert!(
        page.members
            .windows(2)
            .all(|pair| pair[0].joined > pair[1].joined)
    );
}

#[test]
fn filters_search_afresh_and_ticks_go_with_the_list() {
    let mut app = discord_server();
    listing(&mut app, joined(0, 3), Some(3));
    input(&mut app, MemberInput::Select("1001".into()));
    input(&mut app, MemberInput::Select("nobody".into()));
    assert_eq!(members(&app).selected.len(), 1);
    input(&mut app, MemberInput::SelectAll);
    assert!(members(&app).all_selected());
    input(&mut app, MemberInput::SelectAll);
    assert!(members(&app).selected.is_empty());
    input(&mut app, MemberInput::SelectAll);

    let filter = MembersFilter {
        roles: vec!["30".into()],
        ..Default::default()
    };
    let asked = input(&mut app, MemberInput::Filter(filter.clone()));
    let query = searched(&asked).cloned().unwrap();
    assert_eq!((&*query.filter, query.after.as_ref()), (&filter, None));
    let page = members(&app);
    assert!(page.searched() && page.members.is_empty() && page.selected.is_empty());
    assert_eq!(
        searched(&input(&mut app, MemberInput::Filter(filter))),
        None
    );
}

/// What Members had Discord do to several members.
fn did(effects: &[Effect]) -> Option<&MembersAction> {
    match effects {
        [Effect::Backend(Command::Server(ServerCommand::MembersAction { server, action }))]
            if server == SERVER =>
        {
            Some(action)
        }
        _ => None,
    }
}

fn done(app: &mut Application, action: MembersAction, result: Result<MembersOutcome, String>) {
    app.apply(Event::Server(ServerEvent::MembersDone {
        server: SERVER.into(),
        action,
        result,
    }));
}

#[test]
fn prune_counts_before_it_may_go_and_drops_late_counts() {
    let mut app = discord_server_granting(permission::MANAGE_GUILD | permission::KICK_MEMBERS);
    listing(&mut app, joined(0, 3), Some(3));
    let count = input(&mut app, MemberInput::AskPrune);
    let first = did(&count).cloned();
    let Some(first @ MembersAction::PruneCount(query)) = first.as_ref() else {
        panic!("a count");
    };
    assert_eq!((query.days, query.roles.len()), (7, 0));
    // Not before it's known how many go.
    assert!(input(&mut app, MemberInput::Confirm(String::new())).is_empty());
    let count = input(&mut app, MemberInput::PruneDays(30));
    let second = did(&count).cloned().unwrap();
    done(&mut app, first.clone(), Ok(MembersOutcome::Pruned(Some(9))));
    assert!(input(&mut app, MemberInput::Confirm(String::new())).is_empty());
    done(&mut app, second, Ok(MembersOutcome::Pruned(Some(2))));
    let prune = input(&mut app, MemberInput::Confirm(String::new()));
    let prune = did(&prune).cloned().unwrap();
    assert!(matches!(&prune, MembersAction::Prune(query) if query.days == 30));
    done(&mut app, prune.clone(), Err("no".into()));
    assert!(members(&app).dialog.as_ref().unwrap().error.is_some());
    done(&mut app, prune, Ok(MembersOutcome::Pruned(None)));
    assert!(members(&app).dialog.is_none() && members(&app).fetching());

    // Without both permissions there's no Prune.
    let mut app = discord_server_granting(permission::MANAGE_GUILD);
    listing(&mut app, joined(0, 3), Some(3));
    assert!(input(&mut app, MemberInput::AskPrune).is_empty());
}

#[test]
fn ticked_members_are_banned_together_but_for_those_who_outrank() {
    let mut app = discord_server_granting(permission::MANAGE_GUILD | permission::BAN_MEMBERS);
    let mut boss = member(600, 2);
    boss.roles = vec!["40".into()];
    listing(&mut app, vec![member(500, 1), boss], None);
    input(&mut app, MemberInput::SelectAll);
    input(&mut app, MemberInput::AskBan);
    input(&mut app, MemberInput::BanHistory(1));
    let ban = input(&mut app, MemberInput::Confirm("raid".into()));
    let ban = did(&ban).cloned().unwrap();
    assert_eq!(
        ban,
        MembersAction::Ban {
            users: vec!["500".into()],
            delete_seconds: 3600,
            reason: "raid".into(),
        }
    );
    done(&mut app, ban, Ok(MembersOutcome::Done));
    let left: Vec<&str> = members(&app)
        .members
        .iter()
        .map(|member| member.person.id.as_str())
        .collect();
    assert_eq!(left, ["600"]);

    // It takes Manage Server too, as Discord's endpoint does.
    let mut app = discord_server_granting(permission::BAN_MEMBERS);
    listing(&mut app, vec![member(500, 1)], None);
    input(&mut app, MemberInput::SelectAll);
    input(&mut app, MemberInput::AskBan);
    assert!(members(&app).dialog.is_none());
}

#[test]
fn members_shows_in_the_channel_list_by_a_switch_communities_lack() {
    let mut app = discord_server_granting(permission::MANAGE_GUILD);
    listing(&mut app, joined(0, 1), None);
    assert_eq!(members(&app).in_channels(), None, "unknown");
    let now = |features: &[&str]| GuildSettings {
        features: features.iter().map(|one| (*one).to_owned()).collect(),
        ..Default::default()
    };
    app.apply(Event::Server(ServerEvent::ServerSettingsChanged {
        server: SERVER.into(),
        settings: Box::new(now(&[])),
    }));
    assert_eq!(members(&app).in_channels(), Some(false));
    let on = input(&mut app, MemberInput::ShowInChannels);
    assert_eq!(did(&on), Some(&MembersAction::ShowInChannels(true)));
    assert!(input(&mut app, MemberInput::ShowInChannels).is_empty());
    done(
        &mut app,
        MembersAction::ShowInChannels(true),
        Ok(MembersOutcome::Settings(Box::new(now(&[
            "ENABLED_MODERATION_EXPERIENCE_FOR_NON_COMMUNITY",
        ])))),
    );
    assert_eq!(members(&app).in_channels(), Some(true));
    app.apply(Event::Server(ServerEvent::ServerSettingsChanged {
        server: SERVER.into(),
        settings: Box::new(now(&["COMMUNITY"])),
    }));
    assert_eq!(members(&app).in_channels(), None);
}

#[test]
fn a_search_starts_over_and_sorts_as_asked() {
    let mut app = discord_server();
    listing(&mut app, joined(0, 3), Some(3));
    // A search starts over; an answer to what was asked before is dropped.
    let search = app.dispatch(Action::Settings(SettingsAction::Members(
        MemberInput::Search(" bob ".into()),
    )));
    let query = searched(&search).cloned().unwrap();
    assert_eq!((query.text.as_str(), &query.after), ("bob", &None));
    assert!(members(&app).members.is_empty() && members(&app).searched());
    app.apply(Event::Server(ServerEvent::MembersIndexing {
        server: SERVER.into(),
        query: query.clone(),
    }));
    assert!(members(&app).indexing);
    app.apply(Event::Server(ServerEvent::MembersFound {
        server: SERVER.into(),
        query: MembersQuery::default(),
        result: Ok((vec![member(7, 1)], None)),
    }));
    assert!(members(&app).fetching());
    app.apply(Event::Server(ServerEvent::MembersFound {
        server: SERVER.into(),
        query,
        result: Ok((vec![member(7, 1), member(8, 2)], Some(2))),
    }));
    let page = members(&app);
    assert!(!page.fetching() && !page.indexing);
    // Newest first, as Discord's sort 0.
    assert_eq!(page.members[0].person.id, "8");

    // Joined Discord, oldest first: by id.
    let sorted = app.dispatch(Action::Settings(SettingsAction::Members(
        MemberInput::Sort(4),
    )));
    let query = searched(&sorted).cloned().unwrap();
    assert_eq!(query.sort, 4);
    app.apply(Event::Server(ServerEvent::MembersFound {
        server: SERVER.into(),
        query,
        result: Ok((vec![member(9, 3), member(8, 2)], None)),
    }));
    assert_eq!(members(&app).members[0].person.id, "8");
}

#[test]
fn a_listed_members_menu_acts_in_the_settings_server() {
    let mut app = discord_server();
    let mut boss = member(600, 2);
    // Above Alice's Mods.
    boss.roles = vec!["40".into()];
    listing(&mut app, vec![member(500, 1), boss], None);
    assert_eq!(app.member_place("500"), Some(SERVER));
    let choices = app.person_choices("500");
    assert!(choices.contains(&MenuChoice::Kick));
    assert!(!choices.contains(&MenuChoice::Mention));
    // Their listed roles outrank Alice's.
    assert!(!app.person_choices("600").contains(&MenuChoice::Kick));

    app.dispatch(Action::Settings(SettingsAction::AskMember {
        place: SERVER.into(),
        user: "500".into(),
        ask: PersonAsk::Kick,
    }));
    let kick = app.dispatch(Action::Settings(SettingsAction::AnswerPerson(
        "spam".into(),
    )));
    assert!(matches!(
        kick.as_slice(),
        [Effect::Backend(Command::People(PeopleCommand::Member { server, user, .. }))]
            if server == SERVER && user == "500"
    ));
    // Once it's done, Members shows it.
    let again = app.apply(Event::People(PeopleEvent::PersonSaved(Ok(()))));
    let query = searched(&again).unwrap();
    assert_eq!(
        (query.text.as_str(), query.after.as_ref(), query.chunk()),
        ("", None, 250)
    );
}

fn invite(code: &str, inviter: &str, expires: Option<u64>) -> ServerInvite {
    ServerInvite {
        code: code.into(),
        inviter: Some(person(inviter, inviter)),
        channel: "#general".into(),
        uses: 1,
        max_uses: 0,
        expires,
        roles: vec![],
        bypass: false,
        ..Default::default()
    }
}

/// Invites open, for Alice holding Manage Server and Create Invite.
fn invites_open(settings: GuildSettings) -> Application {
    let mut app =
        discord_server_granting(permission::MANAGE_GUILD | permission::CREATE_INSTANT_INVITE);
    open(&mut app, SettingsSection::Invites);
    app.apply(Event::Server(ServerEvent::ServerSettingsLoaded {
        server: SERVER.into(),
        section: SettingsSection::Invites,
        result: Ok(ServerSettingsPage::Invites {
            invites: vec![invite("zzz", "Carol", None), invite("aaa", "bob", Some(1))],
            settings,
        }),
    }));
    app
}

#[test]
fn invites_list_by_inviter_and_revoke_at_once() {
    let mut app = invites_open(GuildSettings::default());
    let codes = |app: &Application| {
        invites(app)
            .invites
            .iter()
            .map(|invite| invite.code.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(codes(&app), ["aaa", "zzz"]);
    assert!(
        app.dispatch(Action::Settings(SettingsAction::Invites(
            InviteInput::Revoke("nope".into())
        )))
        .is_empty()
    );
    let revoke = app.dispatch(Action::Settings(SettingsAction::Invites(
        InviteInput::Revoke("zzz".into()),
    )));
    assert_eq!(asked(&revoke), Some(&InvitesAction::Revoke("zzz".into())));
    app.apply(Event::Server(ServerEvent::InviteRevoked {
        server: SERVER.into(),
        code: "zzz".into(),
        result: Ok(()),
    }));
    assert_eq!(codes(&app), ["aaa"]);

    // Create Invite Link opens the invite dialog; the invite it makes is
    // listed.
    app.dispatch(Action::Settings(SettingsAction::Invites(
        InviteInput::Create,
    )));
    let room = app.state.invite.as_ref().unwrap().room.clone();
    let made = app.apply(Event::Server(ServerEvent::InviteMade {
        room,
        result: Ok("new".into()),
    }));
    assert_eq!(asked(&made), Some(&InvitesAction::Reload));
    app.apply(Event::Server(ServerEvent::InvitesLoaded {
        server: SERVER.into(),
        result: Ok(vec![invite("new", "Alice", None)]),
    }));
    assert_eq!(codes(&app), ["new"]);
}

#[test]
fn security_actions_pause_invites_and_dms_for_some_hours() {
    let now = icebreak_text::clock::now_ms() / 1000;
    let mut app = invites_open(GuildSettings {
        dms_paused_until: Some(now + 600),
        ..GuildSettings::default()
    });
    assert!(!invites(&app).paused(now) && invites(&app).dms_paused(now));
    app.dispatch(Action::Settings(SettingsAction::Invites(
        InviteInput::Security,
    )));
    let draft = invites(&app).security.clone().unwrap();
    assert_eq!((draft.hours, draft.invites, draft.dms), (2, false, true));
    // Save waits for a change.
    assert!(
        app.dispatch(Action::Settings(SettingsAction::Invites(
            InviteInput::SaveSecurity
        )))
        .is_empty()
    );
    app.dispatch(Action::Settings(SettingsAction::Invites(
        InviteInput::Hours(5),
    )));
    app.dispatch(Action::Settings(SettingsAction::Invites(
        InviteInput::Hours(6),
    )));
    app.dispatch(Action::Settings(SettingsAction::Invites(
        InviteInput::PauseInvites,
    )));
    let save = app.dispatch(Action::Settings(SettingsAction::Invites(
        InviteInput::SaveSecurity,
    )));
    assert_eq!(
        asked(&save),
        Some(&InvitesAction::Pause {
            invites: true,
            dms: true,
            hours: 6
        })
    );
    // A refusal keeps the dialog to try again.
    app.apply(Event::Server(ServerEvent::ServerPaused {
        server: SERVER.into(),
        result: Err("no".into()),
    }));
    let draft = invites(&app).security.clone().unwrap();
    assert_eq!((draft.saving, draft.error.as_deref()), (false, Some("no")));
    app.dispatch(Action::Settings(SettingsAction::Invites(
        InviteInput::SaveSecurity,
    )));
    app.apply(Event::Server(ServerEvent::ServerPaused {
        server: SERVER.into(),
        result: Ok((Some(now + 6 * 3600), Some(now + 6 * 3600))),
    }));
    assert!(invites(&app).security.is_none() && invites(&app).paused(now));
}
