//! Devid daemon: owns all state and behaviour; clients talk to it over a unix socket (D-012), or
//! on Windows a named pipe (D-066).

pub mod apache;
pub mod ca;
pub mod caddy;
pub mod commands;
pub mod config;
pub mod db;
pub mod dns;
pub mod helper;
pub mod install;
pub mod logs;
pub mod mail;
pub mod newproject;
pub mod nginx;
pub mod node;
pub mod ondemand;
pub mod paths;
pub mod php;
pub mod phpcgi;
pub mod phpext;
pub mod platform;
pub mod ports;
pub mod protocol;
pub mod readable;
pub mod releases;
pub mod server;
pub mod sites;
pub mod supervisor;
pub mod sys;
pub mod timing;
pub mod valkey;
pub mod valkey_view;
pub mod webserver;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
