use super::*;
use icebreak_protocol::chat::{OnboardingData, OnboardingOption, OnboardingPrompt};

pub(super) fn join_servers(
    command: Command,
    discord: Result<&Discord, &str>,
    events: &UnboundedSender<Event>,
) -> Option<Command> {
    if let Command::Server(ServerCommand::JoinServer { preview, from_link }) = command {
        let code = preview.code.clone();
        let invite = discord::parse_room(&preview.room).map(|(guild, channel)| {
            icebreak_discord_proto::invite::Preview {
                code: preview.code.clone(),
                guild: guild.to_owned(),
                name: preview.name.clone(),
                icon: preview.icon.clone(),
                channel: channel.to_owned(),
                channel_name: preview.channel.clone(),
                channel_type: preview.channel_type,
                members: preview.members,
                online: preview.online,
            }
        });
        match (discord, invite) {
            (Ok(discord), Some(invite)) => {
                let (discord, events) = (discord.clone(), events.clone());
                tokio::spawn(async move {
                    use icebreak_discord_proto::invite::JoinFrom;
                    let from = if from_link {
                        JoinFrom::Link
                    } else {
                        JoinFrom::Dialog
                    };
                    let captchas = events.clone();
                    let result = discord
                        .join_invite(&invite, from, |page| {
                            let _ = captchas.send(Event::Server(ServerEvent::JoinCaptcha {
                                code: invite.code.clone(),
                                page: page.to_owned(),
                            }));
                        })
                        .await
                        .map(|joined| JoinedServer {
                            server: discord::server_id(&joined.guild),
                            room: discord::room_id(&joined.guild, &joined.channel),
                            form: joined.verification_form,
                        })
                        .map_err(|error| {
                            tracing::warn!(error = format!("{error:#}"), "could not join a server");
                            format!("Couldn't join the server: {error}")
                        });
                    let _ = events.send(Event::Server(ServerEvent::ServerJoined { code, result }));
                });
            }
            (discord, _) => {
                let _ = events.send(Event::Server(ServerEvent::ServerJoined {
                    code,
                    result: Err(discord.err().unwrap_or(NOT_DISCORD).into()),
                }));
            }
        }
        return None;
    }
    if let Command::Server(ServerCommand::LoadOnboarding {
        server,
        prompts,
        verification,
    }) = command
    {
        let guild = discord::parse_server(&server).map(str::to_owned);
        match (discord, guild) {
            (Ok(discord), Some(guild)) => {
                let (discord, events) = (discord.clone(), events.clone());
                tokio::spawn(async move {
                    let result: Result<OnboardingData, String> = async {
                        let mut data = OnboardingData::default();
                        if prompts {
                            let loaded = discord
                                .guild_onboarding(&guild)
                                .await
                                .map_err(|error| format!("Couldn't load onboarding: {error}"))?;
                            data.responses = loaded.responses;
                            data.prompts = loaded
                                .prompts
                                .into_iter()
                                .map(|prompt| OnboardingPrompt {
                                    id: prompt.id,
                                    title: prompt.title,
                                    single_select: prompt.single_select,
                                    required: prompt.required,
                                    in_onboarding: prompt.in_onboarding,
                                    options: prompt
                                        .options
                                        .into_iter()
                                        .map(|option| OnboardingOption {
                                            id: option.id,
                                            title: option.title,
                                            description: option.description,
                                            emoji: option.emoji.as_ref().map(discord::shown_emoji),
                                        })
                                        .collect(),
                                })
                                .collect();
                        }
                        if verification {
                            let form = discord
                                .member_verification(&guild)
                                .await
                                .map_err(|error| format!("Couldn't load server rules: {error}"))?;
                            data.verification = Some(to_chat_verification(form));
                        }
                        Ok(data)
                    }
                    .await;
                    let _ = events.send(Event::Server(ServerEvent::OnboardingLoaded {
                        server,
                        result,
                    }));
                });
            }
            (discord, _) => {
                let _ = events.send(Event::Server(ServerEvent::OnboardingLoaded {
                    server,
                    result: Err(discord.err().unwrap_or(NOT_DISCORD).into()),
                }));
            }
        }
        return None;
    }
    if let Command::Server(ServerCommand::SubmitOnboarding {
        server,
        onboarding,
        verification,
    }) = command
    {
        let guild = discord::parse_server(&server).map(str::to_owned);
        match (discord, guild) {
            (Ok(discord), Some(guild)) => {
                let (discord, events) = (discord.clone(), events.clone());
                tokio::spawn(async move {
                    let result: Result<(), String> = async {
                        if let Some(submission) = onboarding {
                            let prompts_seen = submission.prompts_seen.into_iter().collect();
                            let responses_seen = submission.responses_seen.into_iter().collect();
                            discord
                                .submit_onboarding(
                                    &guild,
                                    &submission.responses,
                                    &prompts_seen,
                                    &responses_seen,
                                    submission.update,
                                )
                                .await
                                .map_err(|error| {
                                    format!("Couldn't save onboarding answers: {error}")
                                })?;
                        }
                        if let Some(form) = verification {
                            let fields: Vec<_> = form
                                .fields
                                .into_iter()
                                .map(to_discord_verification_field)
                                .collect();
                            discord
                                .submit_member_verification(
                                    &guild,
                                    form.version.as_deref(),
                                    &fields,
                                )
                                .await
                                .map_err(|error| {
                                    format!("Couldn't submit server verification: {error}")
                                })?;
                        }
                        Ok(())
                    }
                    .await;
                    let _ = events.send(Event::Server(ServerEvent::OnboardingSubmitted {
                        server,
                        result,
                    }));
                });
            }
            (discord, _) => {
                let _ = events.send(Event::Server(ServerEvent::OnboardingSubmitted {
                    server,
                    result: Err(discord.err().unwrap_or(NOT_DISCORD).into()),
                }));
            }
        }
        return None;
    }
    if let Command::Server(ServerCommand::ResolveEvent { guild, event }) = command {
        match discord {
            Ok(discord) => {
                let (discord, events) = (discord.clone(), events.clone());
                tokio::spawn(async move {
                    let result = discord
                        .scheduled_event(&guild, &event)
                        .await
                        .map(|preview| event_preview(&preview))
                        .map_err(|error| {
                            tracing::warn!(
                                error = format!("{error:#}"),
                                "could not look up a scheduled event"
                            );
                            error.to_string()
                        });
                    let _ =
                        events.send(Event::Server(ServerEvent::EventResolved { event, result }));
                });
            }
            Err(error) => {
                let _ = events.send(Event::Server(ServerEvent::EventResolved {
                    event,
                    result: Err(error.into()),
                }));
            }
        }
        return None;
    }
    if let Command::Server(ServerCommand::CreateEvent { server, event }) = command {
        let (discord, events) = (discord.cloned().map_err(str::to_owned), events.clone());
        tokio::spawn(async move {
            let result = async {
                let guild = discord::parse_server(&server).ok_or(NOT_DISCORD)?;
                discord?.create_event(guild, &event).await.map_err(|error| {
                    tracing::warn!(error = format!("{error:#}"), "could not create an event");
                    format!("Couldn't create the event: {error}")
                })
            }
            .await;
            let _ = events.send(Event::Server(ServerEvent::EventCreated { server, result }));
        });
        return None;
    }
    if let Command::Server(ServerCommand::SetEventInterest {
        preview,
        interested,
    }) = command
    {
        let event = preview.event.clone();
        let guild = preview.guild.clone();
        match discord {
            Ok(discord) => {
                let (discord, events) = (discord.clone(), events.clone());
                tokio::spawn(async move {
                    let result = discord
                        .set_event_interest(&guild, &event, interested)
                        .await
                        .map_err(|error| {
                            tracing::warn!(
                                error = format!("{error:#}"),
                                "could not change event interest"
                            );
                            format!("Couldn't change your interest: {error}")
                        });
                    let _ = events.send(Event::Server(ServerEvent::EventInterestSet {
                        event,
                        interested,
                        result,
                    }));
                });
            }
            Err(error) => {
                let _ = events.send(Event::Server(ServerEvent::EventInterestSet {
                    event,
                    interested,
                    result: Err(error.into()),
                }));
            }
        }
        return None;
    }
    if let Command::Account(AccountCommand::ResolveGift { code }) = command {
        match discord {
            Ok(discord) => {
                let (discord, events) = (discord.clone(), events.clone());
                tokio::spawn(async move {
                    let result = discord
                        .gift(&code)
                        .await
                        .map(gift_preview)
                        .map_err(|error| {
                            tracing::warn!(
                                error = format!("{error:#}"),
                                "could not look up a gift"
                            );
                            error.to_string()
                        });
                    let _ = events.send(Event::Account(
                        Network::Discord,
                        AccountEvent::GiftResolved { code, result },
                    ));
                });
            }
            Err(error) => {
                let _ = events.send(Event::Account(
                    Network::Discord,
                    AccountEvent::GiftResolved {
                        code,
                        result: Err(error.into()),
                    },
                ));
            }
        }
        return None;
    }
    if let Command::Account(AccountCommand::RedeemGift { code, room }) = command {
        let channel = room
            .as_deref()
            .and_then(discord::parse_room)
            .map(|(_, channel)| channel.to_owned());
        match discord {
            Ok(discord) => {
                let (discord, events) = (discord.clone(), events.clone());
                tokio::spawn(async move {
                    let result = discord
                        .redeem_gift(&code, channel.as_deref())
                        .await
                        .map_err(|error| {
                            tracing::warn!(error = format!("{error:#}"), "could not redeem a gift");
                            format!("Couldn't redeem the gift: {error}")
                        });
                    let _ = events.send(Event::Account(
                        Network::Discord,
                        AccountEvent::GiftRedeemed { code, result },
                    ));
                });
            }
            Err(error) => {
                let _ = events.send(Event::Account(
                    Network::Discord,
                    AccountEvent::GiftRedeemed {
                        code,
                        result: Err(error.into()),
                    },
                ));
            }
        }
        return None;
    }
    if let Command::Apps(AppsCommand::ResolveOAuth { query }) = command {
        let request = icebreak_discord_proto::oauth::Request::parse(&query);
        match (discord, request) {
            (Ok(discord), Some(request)) => {
                let (discord, events) = (discord.clone(), events.clone());
                tokio::spawn(async move {
                    let result = discord
                        .oauth_preview(&request)
                        .await
                        .map(|preview| oauth_preview(&query, &preview, &request))
                        .map_err(|error| {
                            tracing::warn!(
                                error = format!("{error:#}"),
                                "could not look up an authorization"
                            );
                            error.to_string()
                        });
                    let _ = events.send(Event::Apps(AppsEvent::OAuthResolved { query, result }));
                });
            }
            (discord, _) => {
                let _ = events.send(Event::Apps(AppsEvent::OAuthResolved {
                    query,
                    result: Err(discord
                        .err()
                        .unwrap_or("That isn't an authorization link.")
                        .into()),
                }));
            }
        }
        return None;
    }
    if let Command::Apps(AppsCommand::AuthorizeOAuth { query, guild }) = command {
        let request = icebreak_discord_proto::oauth::Request::parse(&query);
        match (discord, request) {
            (Ok(discord), Some(request)) => {
                let (discord, events) = (discord.clone(), events.clone());
                tokio::spawn(async move {
                    let result = discord
                        .authorize_oauth(&request, guild.as_deref())
                        .await
                        .map_err(|error| {
                            tracing::warn!(
                                error = format!("{error:#}"),
                                "could not authorize an application"
                            );
                            format!("Couldn't authorize it: {error}")
                        });
                    let _ = events.send(Event::Apps(AppsEvent::OAuthAuthorized { query, result }));
                });
            }
            (discord, _) => {
                let _ = events.send(Event::Apps(AppsEvent::OAuthAuthorized {
                    query,
                    result: Err(discord
                        .err()
                        .unwrap_or("That isn't an authorization link.")
                        .into()),
                }));
            }
        }
        return None;
    }
    Some(command)
}
