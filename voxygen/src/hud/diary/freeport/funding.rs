use super::*;

impl Paper<'_, '_> {
    fn header(&mut self, o: &Order, key: &str) {
        self.rect(543., 150., 611., 639., PAGE);
        self.text(
            574.,
            179.,
            19,
            MINT,
            &format!(
                "{}   /   {:08X}   /   {}",
                self.msg("orun-fp-order"),
                o.id.expect("matched order").as_fields().0,
                self.msg(if o.role == Role::Buyer {
                    "orun-fp-buy"
                } else {
                    "orun-fp-sell"
                })
            ),
        );
        self.text(574., 219., 32, WHITE, &self.msg(key));
        self.rect(574., 278., 544., 2., SELECT);
    }

    pub(super) fn coins(&mut self, o: &Order, pick: Selection, time: i64) -> Option<Action> {
        let wallet = o.wallet.as_ref()?;
        let (stake, fee) = o.candidates(pick)?;
        let seller = o.role == Role::Seller;
        let close = wallet.closing();
        let needs_fee = seller || close;
        let slots = self.ids.as_slice();
        self.header(
            o,
            if close {
                "orun-fp-closing-cell"
            } else {
                "orun-fp-funding-cells"
            },
        );
        let mut action = None;
        for (i, coin) in [stake, fee].into_iter().enumerate() {
            let is_fee = i == 1;
            if (is_fee && !needs_fee) || (!is_fee && close) {
                continue;
            }
            self.ids = slots[4 + i * 6..].iter();
            let y = if is_fee && !close { 470. } else { 306. };
            let title = if is_fee {
                "orun-fp-fee-input"
            } else {
                "orun-fp-your-deposit"
            };
            self.text(574., y, 20, MUTED, &self.msg(title));
            if let Some(cell) = coin {
                self.text(
                    574.,
                    y + 34.,
                    23,
                    GOLD,
                    &format!("{} CKB", ckb(cell.capacity)),
                );
                self.text(574., y + 75., 17, WHITE, &cell.hash()[..34]);
                self.text(
                    574.,
                    y + 101.,
                    17,
                    WHITE,
                    &format!("{}   #{}", &cell.hash()[34..], cell.index()?),
                );
                let next = if is_fee {
                    Selection {
                        fee: pick.fee.wrapping_add(1),
                        ..pick
                    }
                } else {
                    Selection {
                        deposit: pick.deposit.wrapping_add(1),
                        ..pick
                    }
                };
                let alt = o.candidates(next)?;
                let other = if is_fee { alt.1 } else { alt.0 };
                if other.is_some_and(|c| (c.hash(), c.index()) != (cell.hash(), cell.index()))
                    && self.button(946., y + 12., 172., &self.msg("orun-fp-next-cell"), false)
                {
                    action = Some(Action::Cycle(is_fee))
                }
            } else {
                let needed = if is_fee {
                    "63.01+"
                } else if seller {
                    "600"
                } else {
                    "1600"
                };
                self.text(
                    574.,
                    y + 44.,
                    20,
                    GOLD,
                    &format!("{}   /   {} CKB", self.msg("orun-fp-no-cell"), needed),
                );
            }
        }
        self.ids = slots[16..].iter();
        self.rect(574., 613., 544., 2., SELECT);
        if let Some(coin) = fee {
            let cost = if close { o.close_fee } else { o.fund_fee };
            self.text(
                574.,
                634.,
                18,
                MINT,
                &format!(
                    "{} {}   /   {} {} CKB",
                    self.msg("orun-fp-tx-fee"),
                    ckb(cost),
                    self.msg("orun-fp-change"),
                    ckb(coin.capacity - cost)
                ),
            );
        } else if !needs_fee {
            self.text(574., 634., 18, MINT, &self.msg("orun-fp-buyer-later"));
        }
        self.text(574., 670., 18, MUTED, &self.msg("orun-fp-no-spend"));
        self.ids = slots[20..].iter();
        if self.button(574., 717., 174., &self.msg("orun-fp-details"), false) {
            action = Some(Action::Refresh)
        }
        if o.held_until.is_some_and(|t| t <= time) {
            self.ids = slots[22..].iter();
            self.text(762., 731., 16, GOLD, &self.msg("orun-fp-stale"));
        } else if (stake.is_some() || close)
            && (fee.is_some() || !needs_fee)
            && self.button(760., 717., 358., &self.msg("orun-fp-choose"), true)
        {
            action = Some(Action::Choose)
        }
        action
    }

    pub(super) fn work(
        &mut self,
        o: &Order,
        events: &[freeport::Event],
        later: bool,
    ) -> Option<Action> {
        self.header(o, "orun-fp-log");
        let source = if o.work.is_some() {
            "orun-fp-receipts"
        } else {
            "orun-fp-evidence"
        };
        self.text(574., 305., 18, MUTED, &self.msg(source));
        let split = events.len() > 4;
        let start = if split && later { 4 } else { 0 };
        let slots = self.ids.as_slice();
        for (i, e) in events.iter().enumerate().skip(start).take(4) {
            let y = 352. + (i - start) as f64 * 85.;
            let label = self.msg(match e.action {
                Lesson::Carry => "orun-fp-carry",
                Lesson::Lift => "orun-fp-lift",
                Lesson::Irrigate => "orun-fp-work",
                Lesson::Handover => "orun-fp-transfer",
                Lesson::Rest => "orun-fp-rest",
            });
            let color = if e.action == Lesson::Handover {
                GOLD
            } else {
                MINT
            };
            self.text(574., y, 22, color, &format!("0{}", i + 1));
            self.text(626., y, 22, color, &label);
            if let Some(h) = o.work.as_ref().and_then(|receipts| receipts.get(i)) {
                self.text(
                    929.,
                    y + 3.,
                    16,
                    MUTED,
                    &format!("{}...{}", &h[..10], &h[60..]),
                );
            }
            self.text(
                574.,
                y + 36.,
                18,
                WHITE,
                &self
                    .lang
                    .get_msg_ctx("orun-fp-progress", &i18n::fluent_args! {
                        "stamina"=>e.stamina,"jobs"=>e.jobs,"revision"=>e.revision,
                    }),
            );
        }
        self.ids = slots[16..].iter();
        let turn = split
            && self.button(
                949.,
                717.,
                169.,
                &self.msg(if later {
                    "orun-fp-back"
                } else {
                    "orun-fp-next"
                }),
                false,
            );
        self.ids = slots[17..].iter();
        self.button(
            574.,
            717.,
            if split { 361. } else { 544. },
            &self.msg("orun-fp-details"),
            false,
        )
        .then_some(Action::History)
        .or(turn.then_some(Action::MoreWork))
    }
}
