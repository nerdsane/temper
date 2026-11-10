//! The design's messages, shared by the programs that compile and those that must not.
#![allow(dead_code)]
use temperd::{Message, Payload};

#[derive(Clone, PartialEq, prost::Message)]
pub struct Empty {}
#[derive(Clone, PartialEq, prost::Message)]
pub struct Deposit {
    #[prost(int64, tag = "1")]
    pub amount: i64,
}
#[derive(Clone, PartialEq, prost::Message)]
pub struct Balance {
    #[prost(int64, tag = "1")]
    pub amount: i64,
}
#[derive(Clone, PartialEq, prost::Message)]
pub struct Transfer {
    #[prost(string, tag = "1")]
    pub id: String,
    #[prost(string, tag = "2")]
    pub to: String,
    #[prost(int64, tag = "3")]
    pub amount: i64,
}
#[derive(Clone, PartialEq, prost::Message)]
pub struct Credit {
    #[prost(string, tag = "1")]
    pub transfer_id: String,
    #[prost(int64, tag = "2")]
    pub amount: i64,
}
#[derive(Clone, PartialEq, prost::Message)]
pub struct Credited {
    #[prost(string, tag = "1")]
    pub transfer_id: String,
}
#[derive(Clone, PartialEq, prost::Message)]
pub struct RetryCredit {
    #[prost(string, tag = "1")]
    pub transfer_id: String,
    #[prost(string, tag = "2")]
    pub to: String,
}
// `btree_map`, because prost encodes a `map`'s `HashMap` in a random order, so the bytes on disk would differ between runs.
#[derive(Clone, PartialEq, prost::Message)]
pub struct AccountState {
    #[prost(int64, tag = "1")]
    pub balance: i64,
    #[prost(btree_map = "string, int64", tag = "2")]
    pub pending: std::collections::BTreeMap<String, i64>,
    #[prost(btree_map = "string, bool", tag = "3")]
    pub applied: std::collections::BTreeMap<String, bool>,
}

// Generated code gets these from prost-build's `enable_type_names`.
macro_rules! named {
    ($($t:ty => $n:literal),* $(,)?) => {$(impl prost::Name for $t {
        const NAME: &'static str = $n;
        const PACKAGE: &'static str = "bank";
    })*};
}
named!(Deposit => "Deposit", Transfer => "Transfer", Credit => "Credit", RetryCredit => "RetryCredit");
impl Message for Deposit {
    type Reply = Balance;
}
impl Message for Transfer {
    type Reply = Empty;
}
impl Message for Credit {
    type Reply = Credited;
}
impl Payload for RetryCredit {}
