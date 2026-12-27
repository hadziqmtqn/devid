# Fix: a card's rows keep its rounded corners

> Date: 2026-12-25 · Branch: `card-corners`

## Problem

In the app, the bottom left corner of every card with two or more rows was square, and the other three were round. It was seen on the Ubuntu VM with 0.26.0-rc.1; macOS and Windows use the same page, and it has been there since the first window (2026-11-05).

Two rarer cases had the same cause: the red "Remove …?" row of an extension covered the corners it touched, and an update card with a single item had square corners at the top.

## Cause

A row under another one draws a shadow in the card's color on its left side, meant to start the line between them further in. The row has no rounded corners, so in the last row the shadow covered the card's corner. In the red row the same shadow left a white strip on the left.

## Fix

In `crates/gui/ui/app.css`, the first and the last child of a card take its corners, which replaces the rule the update items had of their own. The red row has no shadow. The card does not clip what is in it, since menus open from its rows.

## Checked

Ten cards with the app's classes and its real `app.css`, in macOS's WebKit, before and after, light and dark: all corners are round, and the red row is filled to its left edge.

In the built app: seen on the Ubuntu, Arch and CachyOS VMs, where the corner is square in 0.26.0-rc.1 and round in 0.26.0 (2026-12-27). Not looked at there on macOS and Windows.

## Left as it is

The line between the rows has never been visible: the shadow that should only cover its first 12 px also covers the rest. Showing it would change the look of every page, so that is the owner's call.
