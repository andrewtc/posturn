// SPDX-FileCopyrightText: 2026 Andrew T. Christensen <andrew@andrewtc.com>
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use posturn::fixture::ro_sham_bo;
use posturn::Host;

#[test]
#[ignore = "Ctx::emit is a stub. No events will be emitted"]
fn test_ro_sham_bo() {
    const _EXPECTED_ROUNDS : [ro_sham_bo::Round; 3] = [
        ro_sham_bo::Round{ throws: (1, 1), winner: None },
        ro_sham_bo::Round{ throws: (2, 2), winner: None },
        ro_sham_bo::Round{ throws: (2, 1), winner: Some(ro_sham_bo::Player::One) },
    ];
    
    let mut host = Host::new(ro_sham_bo::Game::with_setup(3, 3));

    while host.advance().is_pending() {
        // TODO: Verify expected output after input handling is supported.
    }

    assert_eq!(host.outcome(), Some(ro_sham_bo::Player::One));
}
