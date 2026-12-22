use super::*;

impl DaveSession {
  /// Process proposals from [dave_mls_proposals (27)](https://daveprotocol.com/#dave_mls_proposals-27).
  /// If the user wants to validate that all users in proposals are expected to be in the group, pass them in `expected_user_ids`.
  /// If a [CommitWelcome] is returned, the user should send a [dave_mls_commit_welcome (28)](https://daveprotocol.com/#dave_mls_commit_welcome-28) to the gateway.
  pub fn process_proposals(
    &mut self,
    operation_type: ProposalsOperationType,
    proposals: &[u8],
    expected_user_ids: Option<&[u64]>,
  ) -> Result<Option<CommitWelcome>, ProcessProposalsError> {
    let Some(group) = &mut self.group else {
      return Err(ProcessProposalsError::NoGroup);
    };

    debug!("Processing proposals, optype {:?}", operation_type);

    let proposals: Vec<u8> = VLBytes::tls_deserialize_exact_bytes(proposals)
      .map_err(ProcessProposalsError::DeserializeProposalFailed)?
      .into();

    if operation_type == ProposalsOperationType::APPEND {
      let mut remaining_bytes: &[u8] = &proposals;
      while !remaining_bytes.is_empty() {
        let (mls_message, leftover) = MlsMessageIn::tls_deserialize_bytes(remaining_bytes)
          .map_err(ProcessProposalsError::DeserializeMessageFailed)?;
        remaining_bytes = leftover;

        let protocol_message = mls_message
          .try_into_protocol_message()
          .map_err(ProcessProposalsError::MessageNotPrivateOrPublic)?;

        let ProtocolMessage::PublicMessage(public_message) = &protocol_message else {
          return Err(ProcessProposalsError::UnexpectedWireFormat);
        };

        if public_message.epoch() != group.epoch() {
          return Err(ProcessProposalsError::EpochMismatch);
        }

        if public_message.content_type() != ContentType::Proposal {
          return Err(ProcessProposalsError::UnexpectedContentType);
        }

        if !matches!(public_message.sender(), Sender::External(_)) {
          return Err(ProcessProposalsError::UnexpectedSenderType);
        }

        let processed_message = group.process_message(&self.provider, protocol_message)?;

        match processed_message.into_content() {
          ProcessedMessageContent::ProposalMessage(proposal) => {
            if !matches!(proposal.proposal(), Proposal::Add(_) | Proposal::Remove(_)) {
              return Err(ProcessProposalsError::UnexpectedProposalType);
            }

            if let Proposal::Add(add_proposal) = proposal.proposal() {
              let incoming_user_id = u64::from_be_bytes(
                add_proposal
                  .key_package()
                  .leaf_node()
                  .credential()
                  .serialized_content()
                  .try_into()
                  .map_err(ProcessProposalsError::CredentialContentConvertFailed)?,
              );

              debug!("Storing add proposal for user {incoming_user_id}");

              if let Some(ids) = expected_user_ids
                && !ids.contains(&incoming_user_id)
              {
                return Err(ProcessProposalsError::UnexpectedUser(incoming_user_id));
              }
            } else if let Proposal::Remove(remove_proposal) = proposal.proposal() {
              let leaf_index = remove_proposal.removed();
              let member = group.member(leaf_index);
              let outgoing_user_id = {
                if let Some(member) = member {
                  u64::from_be_bytes(
                    member
                      .serialized_content()
                      .try_into()
                      .unwrap_or([0, 0, 0, 0, 0, 0, 0, 0]),
                  )
                } else {
                  0u64
                }
              };
              debug!(
                "Storing remove proposal for user {outgoing_user_id} (leaf index: {leaf_index})",
              );
            }

            group
              .store_pending_proposal(self.provider.storage(), *proposal)
              .map_err(ProcessProposalsError::StorePendingProposalFailed)?;
          }
          _ => return Err(ProcessProposalsError::MessageNotProposal),
        }
      }
    } else {
      let mut remaining_bytes: &[u8] = &proposals;
      while !remaining_bytes.is_empty() {
        let (proposal_ref, leftover) = ProposalRef::tls_deserialize_bytes(remaining_bytes)
          .map_err(ProcessProposalsError::DeserializeProposalRefFailed)?;
        remaining_bytes = leftover;

        debug!("Removing pending proposal {:?}", proposal_ref);
        group.remove_pending_proposal(self.provider.storage(), &proposal_ref)?;
      }
    }

    // Revert to previous state if there arent any more pending proposals
    let queued_proposal = group.pending_proposals().next();
    if queued_proposal.is_none() {
      debug!("No proposals left to commit, reverting to previous state");
      group
        .clear_pending_commit(self.provider.storage())
        .map_err(ProcessProposalsError::RemovingPendingCommitFailed)?;
      self.pending_commit_bytes = None;
      if self.status == SessionStatus::AWAITING_RESPONSE {
        self.status = {
          if group.epoch().as_u64() != 0 {
            SessionStatus::ACTIVE
          } else {
            SessionStatus::PENDING
          }
        }
      }
      return Ok(None);
    }

    validate_projected_roster(group, group.pending_proposals(), None)?;

    if group.pending_commit().is_some() {
      warn!("A pending commit was already created! Removing...");
      group
        .clear_pending_commit(self.provider.storage())
        .map_err(ProcessProposalsError::RemovingPendingCommitFailed)?;
      self.pending_commit_bytes = None;
    }

    let (commit, welcome, _group_info) = group
      .commit_to_pending_proposals(&self.provider, &self.signer)
      .map_err(ProcessProposalsError::CommitToPendingProposalsFailed)?;

    self.status = SessionStatus::AWAITING_RESPONSE;

    let commit = commit
      .tls_serialize_detached()
      .expect("failed to serialize commit");
    self.pending_commit_bytes = Some(commit.clone());

    let welcome = welcome.map(|mls_message_out| {
      let MlsMessageBodyOut::Welcome(welcome) = mls_message_out.body() else {
        unreachable!("commit returned a non-welcome message as the welcome")
      };

      welcome
        .tls_serialize_detached()
        .expect("failed to serialize welcome")
    });

    Ok(Some(CommitWelcome { commit, welcome }))
  }

  /// Process a welcome message from [dave_mls_welcome (30)](https://daveprotocol.com/#dave_mls_welcome-30).
  /// If the user wants to validate that all users in the welcomed group are expected to be in the group, pass them in `recognized_user_ids`.
  /// Afterwards, prepare the transition with [Self::prepare_transition] to start using the new keys.
  /// Send a [dave_mls_invalid_commit_welcome (31)](https://daveprotocol.com/#dave_mls_invalid_commit_welcome-31) if the welcome couldn't be processed.
  pub fn process_welcome(
    &mut self,
    welcome: &[u8],
    recognized_user_ids: Option<&[u64]>,
  ) -> Result<(), ProcessWelcomeError> {
    // Our pending group is the only group at epoch 0, so any other group is already established
    if let Some(group) = &self.group
      && group.epoch().as_u64() != 0
    {
      return Err(ProcessWelcomeError::AlreadyInGroup);
    }

    let Some(external_sender) = &self.external_sender else {
      return Err(ProcessWelcomeError::NoExternalSender);
    };

    debug!("Processing welcome");

    let mls_group_config = MlsGroupJoinConfig::builder()
      .use_ratchet_tree_extension(true)
      .wire_format_policy(PURE_PLAINTEXT_WIRE_FORMAT_POLICY)
      .build();

    let welcome = Welcome::tls_deserialize_exact_bytes(welcome)?;

    let staged_join =
      StagedWelcome::build_from_welcome(&self.provider, &mls_group_config, welcome)?
        .replace_old_group()
        .build()?;

    if staged_join.group_context().group_id() != &self.group_id {
      return Err(ProcessWelcomeError::UnexpectedGroupId);
    }

    let external_senders = staged_join.group_context().extensions().external_senders();
    let Some(external_senders) = external_senders else {
      return Err(ProcessWelcomeError::ExpectedExternalSenderExtension);
    };

    let [join_external_sender] = external_senders.as_slice() else {
      return Err(ProcessWelcomeError::ExpectedOneExternalSender);
    };

    if join_external_sender != external_sender {
      return Err(ProcessWelcomeError::UnexpectedExternalSender);
    }

    validate_roster(staged_join.members().map(|member| member.credential))?;

    if let Some(ids) = recognized_user_ids {
      for member in staged_join.members() {
        let user_id = u64::from_be_bytes(
          member
            .credential
            .serialized_content()
            .try_into()
            .map_err(ProcessWelcomeError::CredentialContentConvertFailed)?,
        );

        if !ids.contains(&user_id) {
          return Err(ProcessWelcomeError::UnrecognizedUser(user_id));
        }
      }
    }

    if let Some(mut pending_group) = self.group.take() {
      pending_group
        .delete(self.provider.storage())
        .map_err(ProcessWelcomeError::DeletingPendingGroupFailed)?;
    }

    let group = staged_join.into_group(&self.provider)?;

    debug!(
      "Welcomed to group successfully, our leaf index is {:?}, our epoch is {:?}",
      group.own_leaf_index().u32(),
      group.epoch().as_u64()
    );
    self.group = Some(group);
    self.join_key_package_ref = None;
    self.pending_commit_bytes = None;
    self.status = SessionStatus::ACTIVE;

    Ok(())
  }

  /// Process a commit from [dave_mls_announce_commit_transition (29)](https://daveprotocol.com/#dave_mls_announce_commit_transition-29).
  /// Afterwards, prepare the transition with [Self::prepare_transition] to start using the new keys.
  /// Send a [dave_mls_invalid_commit_welcome (31)](https://daveprotocol.com/#dave_mls_invalid_commit_welcome-31) if the commit couldn't be processed.
  ///
  /// Returns `true` if the transition should be prepared, or `false` if the commit was ignored.
  pub fn process_commit(&mut self, commit: &[u8]) -> Result<bool, ProcessCommitError> {
    let Some(group) = &mut self.group else {
      warn!("Ignoring commit without a group");
      return Ok(false);
    };

    if self.status == SessionStatus::PENDING {
      warn!("Ignoring commit for a pending group without queued proposals");
      return Ok(false);
    }

    if group.pending_proposals().next().is_none() {
      return Err(ProcessCommitError::NoQueuedProposals);
    }

    debug!("Processing commit");

    let mls_message = MlsMessageIn::tls_deserialize_exact_bytes(commit)
      .map_err(ProcessCommitError::DeserializeMessage)?;

    let protocol_message = mls_message
      .try_into_protocol_message()
      .map_err(ProcessCommitError::MessageNotPrivateOrPublic)?;

    let is_own_commit = self.pending_commit_bytes.as_deref() == Some(commit);
    if group.epoch().as_u64() == 0 && !is_own_commit {
      return Err(ProcessCommitError::CommitBeforeWelcome);
    }

    if protocol_message.group_id().as_slice() != self.group_id.as_slice() {
      return Err(ProcessCommitError::MessageForDifferentGroup);
    }

    let ProtocolMessage::PublicMessage(public_message) = &protocol_message else {
      return Err(ProcessCommitError::UnexpectedWireFormat);
    };

    if public_message.epoch() != group.epoch() {
      return Err(ProcessCommitError::EpochMismatch);
    }

    if public_message.content_type() != ContentType::Commit {
      return Err(ProcessCommitError::UnexpectedContentType);
    }

    let Sender::Member(committer) = *public_message.sender() else {
      return Err(ProcessCommitError::UnexpectedSenderType);
    };

    match group.process_message(&self.provider, protocol_message) {
      Ok(message) => match message.into_content() {
        ProcessedMessageContent::StagedCommitMessage(staged_commit) => {
          validate_staged_commit(group, &staged_commit, committer)?;
          group.merge_staged_commit(&self.provider, *staged_commit)?;
        }
        _ => return Err(ProcessCommitError::ProcessedMessageNotStagedCommit),
      },
      Err(ProcessMessageError::InvalidCommit(StageCommitError::OwnCommit)) => {
        // This is our own commit, so merge our pending commit instead.
        match &self.pending_commit_bytes {
          Some(expected) if expected.as_slice() == commit => {
            debug!("Found own commit, merging pending commit instead.");
            let Some(staged_commit) = group.pending_commit() else {
              return Err(ProcessCommitError::NoPendingCommit);
            };
            validate_staged_commit(group, staged_commit, group.own_leaf_index())?;
            group.merge_pending_commit(&self.provider)?;
          }
          Some(_) => return Err(ProcessCommitError::OwnCommitMismatch),
          None => return Err(ProcessCommitError::NoPendingCommit),
        }
      }
      Err(error) => return Err(ProcessCommitError::ProcessingMessageFailed(error)),
    }
    self.pending_commit_bytes = None;

    debug!(
      "Commit processed successfully, our leaf index is {:?}, our epoch is {:?}",
      group.own_leaf_index().u32(),
      group.epoch().as_u64()
    );
    self.status = SessionStatus::ACTIVE;

    Ok(true)
  }

}

/// Validates all credentials are basic and non-repeating
/// See https://github.com/discord/libdave/blob/8de72b1f8a2ac3c5a5270755bb8091a62e3c6169/cpp/src/mls/session.cpp#L486-L499
fn validate_roster(roster: impl IntoIterator<Item = Credential>) -> Result<(), RosterError> {
  let mut user_ids = HashSet::new();
  for credential in roster {
    if credential.credential_type() != CredentialType::Basic {
      return Err(RosterError::UnexpectedCredentialType);
    }
    let user_id = u64::from_be_bytes(
      credential
        .serialized_content()
        .try_into()
        .map_err(RosterError::CredentialContentConvertFailed)?,
    );
    if !user_ids.insert(user_id) {
      return Err(RosterError::DuplicateUser(user_id));
    }
  }
  Ok(())
}

/// Validates the roster that results from applying proposals
fn validate_projected_roster<'a>(
  group: &MlsGroup,
  proposals: impl Iterator<Item = &'a QueuedProposal>,
  update_path: Option<(LeafNodeIndex, &LeafNode)>,
) -> Result<(), RosterError> {
  let mut roster: HashMap<LeafNodeIndex, Credential> = group
    .members()
    .map(|member| (member.index, member.credential))
    .collect();
  let mut added = Vec::new();

  for queued_proposal in proposals {
    match queued_proposal.proposal() {
      Proposal::Add(add_proposal) => {
        added.push(add_proposal.key_package().leaf_node().credential().clone());
      }
      Proposal::Remove(remove_proposal) => {
        roster.remove(&remove_proposal.removed());
      }
      Proposal::Update(update_proposal) => {
        if let Sender::Member(index) = queued_proposal.sender() {
          roster.insert(*index, update_proposal.leaf_node().credential().clone());
        }
      }
      _ => {}
    }
  }

  if let Some((committer, leaf_node)) = update_path {
    roster.insert(committer, leaf_node.credential().clone());
  }

  validate_roster(roster.into_values().chain(added))
}

fn validate_staged_commit(
  group: &MlsGroup,
  staged_commit: &StagedCommit,
  committer: LeafNodeIndex,
) -> Result<(), ProcessCommitError> {
  if staged_commit
    .queued_proposals()
    .any(|proposal| proposal.proposal_or_ref_type() != ProposalOrRefType::Reference)
  {
    return Err(ProcessCommitError::UnexpectedNonRefProposal);
  }

  let update_path = staged_commit
    .update_path_leaf_node()
    .map(|leaf_node| (committer, leaf_node));
  validate_projected_roster(group, staged_commit.queued_proposals(), update_path)?;

  Ok(())
}
