use std::sync::mpsc::{Receiver, SyncSender, sync_channel};

use crate::data::{Ticket, TicketDraft, TicketPatch};
use crate::description::TicketDescription;
use crate::store::{TicketId, TicketStore};
use crate::title::TicketTitle;

pub mod data;
pub mod description;
pub mod store;
pub mod title;

pub struct TicketStoreClient {
    sender: SyncSender<Command>,
}

impl TicketStoreClient {
    pub fn insert(&self, draft: TicketDraft) -> Result<TicketId, OverloadedError> {
        let (response_sender, response_receiver) = sync_channel(1);
        self.sender
            .try_send(Command::Insert {
                draft,
                response_channel: response_sender,
            })
            .map_err(|_| OverloadedError)?;

        Ok(response_receiver.recv().unwrap())
    }

    pub fn get(&self, id: TicketId) -> Result<Option<Ticket>, OverloadedError> {
        let (response_sender, response_receiver) = sync_channel(1);
        self.sender
            .try_send(Command::Get {
                id,
                response_channel: response_sender,
            })
            .map_err(|_| OverloadedError)?;

        Ok(response_receiver.recv().unwrap())
    }

    pub fn update(
        &self,
        ticket_patch: TicketPatch,
    ) -> Result<Result<(), VersionMismatchError>, OverloadedError> {
        let (response_sender, response_receiver) = sync_channel(1);
        self.sender
            .try_send(Command::Update {
                patch: ticket_patch,
                response_channel: response_sender,
            })
            .map_err(|_| OverloadedError)?;

        Ok(response_receiver.recv().unwrap())
    }
}

#[derive(Debug, thiserror::Error)]
#[error("This store is overloaded")]
struct OverloadedError;

#[derive(Debug, thiserror::Error)]
#[error("Version mismatch error - ticket was modified concurrenctly")]
struct VersionMismatchError;

enum Command {
    Insert {
        draft: TicketDraft,
        response_channel: SyncSender<TicketId>,
    },
    Get {
        id: TicketId,
        response_channel: SyncSender<Option<Ticket>>,
    },
    Update {
        patch: TicketPatch,
        response_channel: SyncSender<Result<(), VersionMismatchError>>,
    },
}

fn launch(capacity: usize) -> TicketStoreClient {
    let (sender, receiver) = sync_channel(capacity);
    std::thread::spawn(move || server(receiver));
    TicketStoreClient { sender }
}

fn server(receiver: Receiver<Command>) {
    let mut store = TicketStore::new();
    loop {
        match receiver.recv() {
            Ok(Command::Get {
                id,
                response_channel,
            }) => {
                let ticket = store.get(id);
                let _ = response_channel.send(ticket.cloned());
            }
            Ok(Command::Insert {
                draft,
                response_channel,
            }) => {
                let id = store.add_ticket(draft);
                let _ = response_channel.send(id);
            }
            Ok(Command::Update {
                patch,
                response_channel,
            }) => {
                let ticket = store.get_mut(patch.id);
                if let Some(ticket) = ticket {
                    if ticket.version != patch.version {
                        let _ = response_channel.send(Err(VersionMismatchError));
                        continue;
                    }

                    if let Some(title) = patch.title {
                        ticket.title = title;
                    }

                    if let Some(description) = patch.description {
                        ticket.description = description;
                    }

                    if let Some(status) = patch.status {
                        ticket.status = status;
                    }

                    ticket.version += 1;
                    let _ = response_channel.send(Ok(()));
                }
            }
            Err(_) => {
                break;
            }
        }
    }
}
fn main() {
      let client = launch(10);

      let ticket_id = client.insert(TicketDraft {
          title: TicketTitle("Original title".to_string()),
          description: TicketDescription("Original description".to_string()),
          version: 1,
      }).unwrap();

      // Both clients read the ticket at version 1
      let alice_view = client.get(ticket_id).unwrap().unwrap();
      let bob_view   = client.get(ticket_id).unwrap().unwrap();
      assert_eq!(alice_view.version, 1);
      assert_eq!(bob_view.version, 1);

      // Alice updates first — should succeed
      let alice_result = client.update(TicketPatch {
          id: ticket_id,
          title: Some(TicketTitle("Alice's title".to_string())),
          description: None,
          status: None,
          version: alice_view.version,
      }).unwrap();
      println!("Alice: {alice_result:?}");   // Ok(())

      // Bob updates using his *stale* version=1 — should fail
      let bob_result = client.update(TicketPatch {
          id: ticket_id,
          title: Some(TicketTitle("Bob's title".to_string())),
          description: None,
          status: None,
          version: bob_view.version,
      }).unwrap();
      println!("Bob:   {bob_result:?}");     // Err(VersionMismatchError)

      // Bob re-reads, then retries with the fresh version — should succeed
      let fresh = client.get(ticket_id).unwrap().unwrap();
      let bob_retry = client.update(TicketPatch {
          id: ticket_id,
          title: Some(TicketTitle("Bob's title (retry)".to_string())),
          description: None,
          status: None,
          version: fresh.version,
      }).unwrap();
      println!("Bob retry: {bob_retry:?}");  // Ok(())

      println!("Final: {:?}", client.get(ticket_id).unwrap());
  }
