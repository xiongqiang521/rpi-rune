//! Interactive tool approval broker for one host connection.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rpi_rune_protocol::{
    ApprovalDecision, ApprovalRequest, ApprovalResolveParams, RpcNotification,
};
use tokio::sync::{mpsc, oneshot};

use crate::Outgoing;

const APPROVAL_TIMEOUT: Duration = Duration::from_secs(300);

pub struct ApprovalBroker {
    out: mpsc::UnboundedSender<Outgoing>,
    pending: Mutex<HashMap<String, oneshot::Sender<ApprovalDecision>>>,
    next: AtomicU64,
}

impl ApprovalBroker {
    pub fn new(out: mpsc::UnboundedSender<Outgoing>) -> Arc<Self> {
        Arc::new(Self {
            out,
            pending: Mutex::new(HashMap::new()),
            next: AtomicU64::new(1),
        })
    }

    pub async fn request(
        &self,
        session_id: &str,
        tool: &str,
        args: serde_json::Value,
    ) -> ApprovalDecision {
        let request_id = format!("apr-{}", self.next.fetch_add(1, Ordering::Relaxed));
        let (sender, receiver) = oneshot::channel();
        match self.pending.lock() {
            Ok(mut pending) => {
                pending.insert(request_id.clone(), sender);
            }
            Err(poisoned) => {
                poisoned.into_inner().insert(request_id.clone(), sender);
            }
        }
        let request = ApprovalRequest {
            request_id: request_id.clone(),
            session_id: session_id.to_string(),
            tool: tool.to_string(),
            args,
        };
        let sent = self
            .out
            .send(Outgoing::Notification(RpcNotification::approval(&request)))
            .is_ok();
        if !sent {
            self.remove(&request_id);
            return ApprovalDecision::Deny;
        }

        match tokio::time::timeout(APPROVAL_TIMEOUT, receiver).await {
            Ok(Ok(decision)) => decision,
            _ => {
                self.remove(&request_id);
                ApprovalDecision::Deny
            }
        }
    }

    pub fn resolve(&self, request_id: &str, decision: ApprovalDecision) -> bool {
        self.remove(request_id)
            .map(|sender| sender.send(decision).is_ok())
            .unwrap_or(false)
    }

    pub fn resolve_params(&self, params: ApprovalResolveParams) -> bool {
        self.resolve(&params.request_id, params.decision)
    }

    fn remove(&self, request_id: &str) -> Option<oneshot::Sender<ApprovalDecision>> {
        match self.pending.lock() {
            Ok(mut pending) => pending.remove(request_id),
            Err(poisoned) => poisoned.into_inner().remove(request_id),
        }
    }
}

impl Drop for ApprovalBroker {
    fn drop(&mut self) {
        if let Ok(mut pending) = self.pending.lock() {
            for (_, sender) in pending.drain() {
                let _ = sender.send(ApprovalDecision::Deny);
            }
        }
    }
}
