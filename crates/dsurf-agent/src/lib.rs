//! Agent primitives (PLAN.md §5.1).
//!
//! [`snapshot`] turns a CDP
//! `Accessibility.getFullAXTree` reply into a compact, model-friendly outline
//! where every element the agent may act on carries a ref (`e12`). Refs map
//! to Chromium `backendDOMNodeId`s, which stay valid across snapshots of the
//! same document; actions resolve them back through DevTools.
//!
//! Page text in a snapshot is **untrusted data** (PLAN.md §6): callers must
//! wrap it as such before it reaches a model.

#![forbid(unsafe_code)]

pub mod actions;
pub mod cache;
pub mod evals;
pub mod run;
pub mod safety;
pub mod snapshot;
