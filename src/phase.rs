// SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
//
// SPDX-License-Identifier: MIT OR Apache-2.0

pub trait Phase : 'static {
    type Output;
    type Priority : Ord + 'static;
}
