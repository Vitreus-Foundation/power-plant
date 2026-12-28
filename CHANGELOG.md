# Changelog

Changelog for the Vitreus runtime.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
Versions are the runtime's `spec_version`, not [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- Add the `development`, `local_testnet` and `devnet` genesis presets to the `GenesisBuilder` runtime API
- Add the `RewardFailed` event to `pallet-energy-generation`

### Changed

- Report the reward destination in the `Rewarded` event of `pallet-energy-generation`
- Move the metadata types of `pallet-reputation` to new paths without changing their encoding
- Make every stash its own controller in `pallet-energy-generation` and reject other controllers in `bond`
- Rename the `controller` argument of the `chill_other` and `force_chill` calls to `stash` in `pallet-energy-generation`
- Rename the `controller` field of the `Cooperated` event to `stash` in `pallet-energy-generation`

### Removed

- Remove unused errors and storage items from `pallet-energy-generation`
- Remove the `set_controller` call from `pallet-energy-generation`

### Fixed

- Fix `pallet-reputation` setting an incorrect reputation tier after a slash
- Fix `pallet-reputation` calculating incorrect points for a new account
- Fix `pallet-reputation` slashing extra points
- Pay rewards of a cooperator that withdrew its whole stake before the payout in `pallet-energy-generation`

## [217] - 2026-12-22

### Added

- Slash validators 50% for BEEFY fork voting and future block voting
- Slash validators 2% for approving an invalid parachain block
- Charge the new `if_else` and `dispatch_as_fallible` calls of `pallet-utility` by the calls inside them
- Make the new `remove_upgrade_cooldown` of `paras` burn 1000 gVolt of VNRG per day of cooldown left
- Add the `RuntimeViewFunction` runtime API

### Changed

- Upgrade the runtime to Polkadot SDK stable2512 and Frontier stable2512
- Move the EVM version from Shanghai to Cancun
- Require the new `authorization_list` argument in `call`, `create` and `create2` of `pallet-evm`
- Update runtime APIs to `EthereumRuntimeRPCApi` v6, `BeefyApi` v6, `XcmPaymentApi` v2, `DryRunApi` v2, `MmrApi` v3 and `ParachainHost` v15
- Move the `pallet-energy-generation` stake from locked to reserved balance, leaving the existential deposit free
- Let voters in `pallet-democracy` and `pallet-elections-phragmen` vote with their total balance, not only the free one
- Make `pallet-assets` reject asset ids above `u32::MAX`
- Make `pallet-launchpad` create tokens with ids from 2^31 to `u32::MAX`, on testnet
- Update `pallet-vitreus-dex`, `pallet-launchpad` and `pallet-launch-treasury`, on testnet

### Removed

- Remove the solver marketplace from `pallet-vitreus-dex`, on testnet

### Fixed

- Fix `pallet-energy-fee` so that signed EVM calls from accounts without VNRG no longer fail
- Make `pallet-energy-generation` send unpaid offence reporter rewards to the Treasury instead of burning them
- Return the bonds of unapproved `pallet-treasury` spend proposals and remove the proposals

## [216] - 2026-11-19

### Added

- Add the `EnergyExchangeFailed` event to `pallet-treasury-extension`
- Add the `NftMintFailed` event to `pallet-nac-managing`
- Add a per-session payout quota on energy sales to `pallet-dynamic-energy`, off by default
- Add `max_amount_in` to the EnergyBroker runtime API to query how much a swap path can take

### Changed

- Refactor the energy exchanges of `pallet-energy-fee` and `pallet-treasury-extension` and add `max_amount_out` to them
- Limit the treasury's energy sales in `pallet-treasury-extension` to the broker's liquidity
- Report the energy sold per asset in the `EnergyExchanged` event of `pallet-treasury-extension`
- Make `pallet-treasury-extension` sell the treasury's energy before the exchange rate update
- Switch parachains from `ParaAssignmentProvider` to coretime without a broker chain
- Limit LNRG sales in `pallet-energy-broker` to the payout quota
- Make the converters of `pallet-energy-broker` report a conversion rate instead of amounts
- Make `max_amount_out` of the EnergyBroker runtime API return `None` for a path that can't be priced
- Lower `MaxCooperations` of `pallet-energy-generation` from 256 to 16
- Set `SpendPeriod` of the treasury to 1 day and `SpendThreshold` of `pallet-treasury-extension` to 1%, on testnet
- Raise the default graduation target of `pallet-launchpad` from 3,000 to 4,600,000 VTRS, on testnet
- Let only Root submit public proposals in `pallet-democracy` and lengthen its periods, on testnet

### Removed

- Remove `pallet-uniques` and other unused dependencies from the runtime
- Remove the unused `NacRunner` and other dead EVM code from the runtime
- Remove the `Sha3FIPS256` EVM precompile at 0x400

### Fixed

- Make the treasury's VNRG sales in `pallet-treasury-extension` atomic
- Stop re-creating the treasury's energy accounts every session in `pallet-treasury-extension`
- Fix `pallet-privileges` reward claims for VIPP-only accounts and reject invalid reward shares without consuming points
- Pick a free item id when `pallet-nac-managing` mints NAC and VIPP NFTs
- Charge `pallet-sudo` calls by weight
- Make signed EVM calls prepay a refundable fee in `pallet-energy-fee` and reject those that can't also pay the EVM fee
- Round up the input of swaps and quotes for an exact output in `pallet-energy-broker`
- Make `pallet-energy-generation` slash and elect validators by stake without the exposure multipliers

## [215] - 2026-10-19

### Added

- Add `max_amount_out` to the EnergyBroker runtime API to query how much a swap path can supply
- Add a `Launchpad` proxy type on testnet

### Changed

- Improve validation and error reporting in `pallet-energy-broker`
- Make the EnergyBroker `quote_price_*` runtime APIs return `None` when the output exceeds `max_amount_out`
- Make the EnergyFee `estimate_call_fee` runtime API return `None` when the broker cannot sell the VNRG missing for the fee
- Reject a zero value in `set_annual_percentage_rate` of `pallet-dynamic-energy`
- Reject coefficients that can overflow the multiplier in `set_multiplier_coefficients` of `pallet-dynamic-energy`
- Restrict XCM `send` to governance and disable `execute` and reserve transfers
- Drop the delivery fee for outbound XCM to parachains
- Raise the storage deposits of `pallet-proxy`, `pallet-multisig`, `pallet-preimage` and the voting bond of `pallet-elections-phragmen`
- Set `spec_name` to `vitreus-power-plant-testnet` on testnet
- Make successful `pallet-launchpad` buys and sells free (`Pays::No`) at or above 200× one call's energy fee, priced through the energy broker, on testnet
- Require the recipient of `pallet-vitreus-dex` `swap_exact_tokens_for_tokens` to be the signer, on testnet

### Removed

- Remove the `NativeAsset` constant from `pallet-energy-broker`
- Remove the `SessionsPerEra` constant from `pallet-dynamic-energy`
- Remove `pallet-manual-bridge` and clear its storage

### Fixed

- Fix the `QuotePrice` implementation in `pallet-energy-broker` to return `None` when the output exceeds `max_amount_out`
- Fix energy sale tracking in `pallet-energy-broker`
- Roll back failed `pallet-energy-broker` swaps made by other pallets
- Reject EVM transactions in the transaction pool when the broker cannot sell the VNRG missing for their fee
- Fix exchange rate and energy generation edge cases in `pallet-dynamic-energy`

## [214] - 2026-09-25

### Added

- Add energy conversion from LNRG and SNRG to VNRG
- Add `pallet-vitreus-dex` on testnet
- Add `pallet-launchpad` on testnet
- Add `pallet-launch-treasury` on testnet

### Changed

- Refactor `pallet-energy-broker`
- Refactor and update XCM configuration to use VNRG as the fee payment asset
- Set slash defer duration to 6 days

## [213] - 2025-03-23

### Added

- Add new extrinsics to `pallet-privileges`: `force_set_vip_points`, `force_set_vipp_points`, `set_rewards`, `claim_rewards` 
- Add TechnicalCommittee treasury
- Add lower bound for energy generation

### Changed

- Reduce treasury spending limit to 500k VTRS for Council motions
- Lower `ParaDeposit` to 1000 VTRS on testnet
- Raise `LeasePeriod` to 1 week on testnet

## [212] - 2025-03-05

### Added

- Add support for three energy assets
- Add runtime API to retrieve supported swap paths

## [211] - 2025-02-15

### Added

- Add `pallet-assets-freezer`
- Add `quote_price_exact_tokens_for_tokens` and `quote_price_tokens_for_exact_tokens` to EnergyBroker runtime API

## [210] - 2025-02-11

### Added

- Add dynamic fee recycling rate calculation based on treasury balance
- Refund fees for successful `payout_stakers` calls
- Runtime API to access parameters used for energy generation and exchange rate calculations

### Changed

- Refactor `pallet-energy-fee` to improve structure and maintainability
- Update fee system to recycle a portion of fees instead of burning them entirely

### Removed

- Remove old migrations

### Fixed

- Fix fee refunds for feeless transactions
