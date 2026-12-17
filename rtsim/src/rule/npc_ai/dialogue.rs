use super::*;

pub fn general<S: State>(tgt: ActorId, session: DialogueSession) -> impl Action<S> {
    now(move |ctx, _| {
        let mut responses = Vec::new();

        // Job-dependent responses
        match &ctx.npc.job {
            Some(Job::Hired(by, _)) if *by == tgt => {
                responses.push((
                    Response::from(Content::localized("dialogue-cancel_hire")),
                    session
                        .say_statement(Content::localized("npc-dialogue-hire_cancelled"))
                        .then(just(move |ctx, _| ctx.controller.end_hiring()))
                        .boxed(),
                ));
            },
            _ => {},
        }

        if let Some(Profession::Captain) = &ctx.actor.profession() {
            responses.push((
                Response::from(Content::localized("dialogue-question-where-ship-going")),
                dialogue::where_are_we_going_next(session).boxed(),
            ));
        }

        // General informational questions
        responses.push((
            Response::from(Content::localized("dialogue-question-directions")),
            dialogue::directions(session).boxed(),
        ));
        responses.push((
            Response::from(Content::localized("dialogue-question-site")),
            dialogue::about_site(session).boxed(),
        ));
        responses.push((
            Response::from(Content::localized("dialogue-question-self")),
            dialogue::about_self(session).boxed(),
        ));
        responses.push((
            Response::from(Content::localized("dialogue-question-sentiment")),
            dialogue::sentiments(tgt, session).boxed(),
        ));

        // Local activities
        responses.push((
            Response::from(Content::localized("dialogue-play_game")),
            dialogue::games(session).boxed(),
        ));

        responses.push((
            Response::from(Content::localized("dialogue-finish")),
            session
                .say_statement(Content::localized("npc-goodbye"))
                .boxed(),
        ));

        session.ask_question(Content::localized("npc-question-general"), responses)
    })
}

fn about_site<S: State>(session: DialogueSession) -> impl Action<S> {
    now(move |ctx, _| {
        if let Some(site_name) = util::site_name(ctx, ctx.actor.current_site) {
            let mut action = session
                .say_statement(
                    Content::localized("npc-info-current_site").with_arg("site", site_name),
                )
                .boxed();

            if let Some(current_site) = ctx.actor.current_site
                && let Some(current_site) = ctx.data.sites.get(current_site)
            {
                for mention_site in &current_site.nearby_sites_by_size {
                    if ctx.rng.random_bool(0.5)
                        && let Some(content) = tell_site_content(ctx, *mention_site)
                    {
                        action = action.then(session.say_statement(content)).boxed();
                    }
                }
            }

            action
        } else {
            session
                .say_statement(Content::localized("npc-info-unknown"))
                .boxed()
        }
    })
}

fn about_self<S: State>(session: DialogueSession) -> impl Action<S> {
    now(move |ctx, _| {
        let name = Content::localized("npc-info-self_name")
            .with_arg("name", ctx.actor.get_name().as_deref().unwrap_or("unknown"));

        let job = ctx
            .actor
            .profession()
            .map(|p| match p {
                Profession::Farmer => "noun-role-farmer",
                Profession::Hunter => "noun-role-hunter",
                Profession::Merchant => "noun-role-merchant",
                Profession::Guard => "noun-role-guard",
                Profession::Adventurer(_) => "noun-role-adventurer",
                Profession::Blacksmith => "noun-role-blacksmith",
                Profession::Chef => "noun-role-chef",
                Profession::Alchemist => "noun-role-alchemist",
                Profession::Pirate(_) => "noun-role-pirate",
                Profession::Cultist => "noun-role-cultist",
                Profession::Herbalist => "noun-role-herbalist",
                Profession::Captain => "noun-role-captain",
            })
            .map(|p| Content::localized("npc-info-role").with_arg("role", Content::localized(p)))
            .unwrap_or_else(|| Content::localized("noun-role-none"));

        let home = if let Some(site_name) = util::site_name(ctx, ctx.actor.home) {
            Content::localized("npc-info-self_home").with_arg("site", site_name)
        } else {
            Content::localized("npc-info-self_homeless")
        };

        session
            .say_statement(name)
            .then(session.say_statement(job))
            .then(session.say_statement(home))
    })
}

fn where_are_we_going_next<S: State>(session: DialogueSession) -> impl Action<S> {
    now(move |ctx, _| match ctx.actor.profession() {
        Some(Profession::Captain) => {
            let msg = if let Some(assigned_route) =
                ctx.data.airship_sim.assigned_routes.get(&ctx.actor_id)
            {
                let dests = ctx.data.airship_sim.next_destinations(
                    &ctx.world.civs().airships,
                    &ctx.world.sim().map_size_lg(),
                    assigned_route.0,
                    ctx.controller.current_airship_pilot_leg,
                );

                if let Some(dests) = dests {
                    let first_site_name = ctx
                        .index
                        .sites
                        .get(dests.0.site_id)
                        .name()
                        .unwrap_or("Unknown Site")
                        .to_string();
                    let next_site_name = ctx
                        .index
                        .sites
                        .get(dests.1.site_id)
                        .name()
                        .unwrap_or("Unknown Site")
                        .to_string();

                    let first_site_vec = dests.0.approach_transition_pos - ctx.actor.wpos.xy();
                    let first_site_dir = Direction::from_dir(first_site_vec).localize_npc();

                    let next_site_vec = dests.1.approach_transition_pos - ctx.actor.wpos.xy();
                    let next_site_dir = Direction::from_dir(next_site_vec).localize_npc();

                    Content::localized("npc-speech-pilot-where_heading_now")
                        .with_arg("dir", first_site_dir)
                        .with_arg("dst", first_site_name)
                        .with_arg("ndir", next_site_dir)
                        .with_arg("ndst", next_site_name)
                } else {
                    Content::localized("npc-speech-pilot-unknown_destination")
                }
            } else {
                Content::localized("npc-speech-pilot-unknown_destination")
            };

            session.say_statement(msg)
        },
        _ => session.say_statement(Content::localized(
            "npc-speech-where_are_we_going_wrong_profession",
        )),
    })
}

fn sentiments<S: State>(tgt: ActorId, session: DialogueSession) -> impl Action<S> {
    session.ask_question(Content::Plain("...".to_string()), [(
        Content::localized("dialogue-me"),
        now(move |ctx, _| {
            if ctx.sentiments.toward(tgt).is(Sentiment::ALLY) {
                session.say_statement(Content::localized("npc-response-like_you"))
            } else if ctx.sentiments.toward(tgt).is(Sentiment::RIVAL) {
                session.say_statement(Content::localized("npc-response-dislike_you"))
            } else {
                session.say_statement(Content::localized("npc-response-ambivalent_you"))
            }
        }),
    )])
}

fn directions<S: State>(session: DialogueSession) -> impl Action<S> {
    now(move |ctx, _| {
        let mut responses = Vec::new();

        if let Some(current_site) = ctx.actor.current_site
            && let Some(ws_id) = ctx.data.sites[current_site].world_site
        {
            let direction_to_nearest =
                |f: fn(&&world::site::Plot) -> bool,
                 plot_name: fn(&world::site::Plot) -> Content| {
                    now(move |ctx, _| {
                        let ws = ctx.index.sites.get(ws_id);
                        if let Some(p) = ws.plots().filter(f).min_by_key(|p| {
                            ws.tile_center_wpos(p.root_tile())
                                .distance_squared(ctx.actor.wpos.xy().as_())
                        }) {
                            session
                                .give_marker(
                                    Marker::at(ws.tile_center_wpos(p.root_tile()).as_())
                                        .with_label(plot_name(p)),
                                )
                                .then(
                                    session.say_statement(Content::localized(
                                        "npc-response-directions",
                                    )),
                                )
                                .boxed()
                        } else {
                            session
                                .say_statement(Content::localized("npc-response-doesnt_exist"))
                                .boxed()
                        }
                    })
                    .boxed()
                };

            responses.push((
                Content::localized("dialogue-direction-tavern"),
                direction_to_nearest(
                    |p| matches!(p.kind(), PlotKind::Tavern(_)),
                    |p| match p.kind() {
                        PlotKind::Tavern(t) => Content::Plain(t.name.clone()),
                        _ => unreachable!(),
                    },
                ),
            ));
            responses.push((
                Content::localized("dialogue-direction-plaza"),
                direction_to_nearest(
                    |p| matches!(p.kind(), PlotKind::Plaza(_)),
                    |_| Content::localized("hud-map-plaza"),
                ),
            ));
            responses.push((
                Content::localized("dialogue-direction-workshop"),
                direction_to_nearest(
                    |p| p.is_workshop(),
                    |_| Content::localized("hud-map-workshop"),
                ),
            ));
            responses.push((
                Content::localized("dialogue-direction-airship_dock"),
                direction_to_nearest(
                    |p| p.airship_dock_info().is_some(),
                    |_| Content::localized("hud-map-airship_dock"),
                ),
            ));
        }

        session.ask_question(Content::localized("npc-question-directions"), responses)
    })
}

fn rock_paper_scissors<S: State>(session: DialogueSession) -> impl Action<S> {
    now(move |ctx, _| {
        #[derive(PartialEq, Eq, Clone, Copy)]
        enum RockPaperScissor {
            Rock,
            Paper,
            Scissors,
        }
        use RockPaperScissor::*;
        impl RockPaperScissor {
            fn i18n_key(&self) -> &'static str {
                match self {
                    Rock => "dialogue-game-rock",
                    Paper => "dialogue-game-paper",
                    Scissors => "dialogue-game-scissors",
                }
            }
        }
        fn end<S: State>(
            session: DialogueSession,
            our: RockPaperScissor,
            their: RockPaperScissor,
        ) -> impl Action<S> {
            let draw = our == their;
            let we_win = matches!(
                (our, their),
                (Rock, Scissors) | (Paper, Rock) | (Scissors, Paper)
            );
            let result = if draw {
                "dialogue-game-draw"
            } else if we_win {
                "dialogue-game-win"
            } else {
                "dialogue-game-lose"
            };

            session
                .say_statement(Content::localized(our.i18n_key()))
                .then(session.say_statement(Content::localized(result)))
        }
        let choices = [Rock, Paper, Scissors];
        let our_choice = choices
            .choose(&mut ctx.rng)
            .expect("We have a non-empty array");

        let choices = choices.map(|choice| {
            (
                Response::from(Content::localized(choice.i18n_key())),
                end(session, *our_choice, choice),
            )
        });

        session.ask_question(
            Content::localized("dialogue-game-rock_paper_scissors"),
            choices,
        )
    })
}

fn games<S: State>(session: DialogueSession) -> impl Action<S> {
    let games = [(
        Response::from(Content::localized("dialogue-game-rock_paper_scissors")),
        rock_paper_scissors(session),
    )];

    session.ask_question(Content::localized("dialogue-game-what_game"), games)
}
