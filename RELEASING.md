# Reviewing a release

Keep source snapshots and redistributable installers separate. Only publish approved immutable versions. Assign a new version to changes.

1. Review the candidate tree for personal paths, history, private package files, keys, device identifiers, codes, media and proprietary resources. Use simulated data in demonstrations.
2. Confirm versions in the desktop, setup, lockfiles and packaging scripts. Rebuild and test from a clean checkout. Verify old preferences and pairing migration, opt-in controls and failure recovery. [Build guide](docs/build.md)
3. Compare the resolved dependency inventory with [third-party notices](THIRD_PARTY_NOTICES.md). Verify the SeaHash package metadata and MIT attribution, plus the license files under nested LICENSES directories. Preserve notices and obtain complete corresponding sources, build inputs and any required source delivery paths for actual combinations. Review the AGPL sync library, media codecs, plugins, firmware, drivers, fonts and trademarks separately.
4. Verify both installer variants, hash pins, restricted firewall rules and real-device behavior in a test environment. Check consent, pairing, upgrades, removal and rollback. Sign only on the authorized build host.
5. Use the project's approved release pipeline for binary artifacts. Stop if the product is unregistered, approval is missing or a gate cannot be verified. Keep the last approved version available. Never upload an unchecked development installer to a public release.

Only the [Windows online setup](docs/releases/0.8.1-beta.1.md) is intended for public distribution. Keep the fully populated test fixture local.
