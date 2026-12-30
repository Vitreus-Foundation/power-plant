#![cfg_attr(not(feature = "std"), no_std)]
// `construct_runtime!` does a lot of recursion and requires us to increase the limit to 256 (well, actually to 512).
#![recursion_limit = "512"]
#![allow(clippy::identity_op, clippy::new_without_default, clippy::or_fun_call)]
// #![cfg_attr(feature = "runtime-benchmarks", deny(unused_crate_dependencies))]

extern crate alloc;

// Make the WASM binary available.
#[cfg(feature = "std")]
include!(concat!(env!("OUT_DIR"), "/", env!("VITREUS_WASM_BINARY_FILE")));

use core::cmp::Ordering;

use frame_support::PalletId;
use polkadot_primitives::{Id as ParaId, ValidatorId, ValidatorIndex};

use polkadot_runtime_common::{auctions, paras_registrar, paras_sudo_wrapper, prod_or_fast, slots};

use polkadot_runtime_parachains::{
    assigner_coretime as parachains_assigner_coretime, configuration as parachains_configuration,
    configuration::ActiveConfigHrmpChannelSizeAndCapacityRatio,
    coretime, disputes as parachains_disputes,
    disputes::slashing as parachains_slashing,
    dmp as parachains_dmp, hrmp as parachains_hrmp, inclusion as parachains_inclusion,
    inclusion::{AggregateMessageOrigin, UmpQueueId},
    initializer as parachains_initializer, on_demand as parachains_assigner_on_demand,
    origin as parachains_origin, paras as parachains_paras,
    paras_inherent as parachains_paras_inherent, scheduler as parachains_scheduler,
    session_info as parachains_session_info, shared as parachains_shared,
};

use frame_support::pallet_prelude::{DispatchError, DispatchResult, RuntimeDebug};
use frame_support::traits::tokens::{
    fungible::{HoldConsideration, Inspect as FungibleInspect},
    imbalance::{ResolveAssetTo, ResolveTo},
    Fortitude, Precision, Preservation,
};
use frame_support::traits::{
    Equals, LinearStoragePrice, PrivilegeCmp, ProcessMessage, ProcessMessageError, WithdrawReasons,
};
use parity_scale_codec::{Compact, Decode, DecodeWithMemTracking, Encode, MaxEncodedLen};
use sp_core::{crypto::KeyTypeId, H160, H256};
use sp_runtime::traits::{AccountIdConversion, Convert, ConvertInto, Keccak256, One, Zero};
use sp_runtime::{
    generic, impl_opaque_keys,
    traits::{
        BlakeTwo256, DispatchInfoOf, Get, IdentifyAccount, IdentityLookup, OpaqueKeys, Verify,
    },
    transaction_validity::TransactionPriority,
    FixedI128, FixedPointNumber, FixedU128, FixedU64, Perbill, Percent, Permill,
};
use sp_staking::{EraIndex, SessionIndex};
use sp_std::prelude::*;
use sp_version::RuntimeVersion;
// Substrate FRAME
#[cfg(feature = "with-paritydb-weights")]
use frame_support::weights::constants::ParityDbWeight as RuntimeDbWeight;
#[cfg(feature = "with-rocksdb-weights")]
use frame_support::weights::constants::RocksDbWeight as RuntimeDbWeight;
use frame_support::{
    construct_runtime, derive_impl,
    dispatch::GetDispatchInfo,
    dynamic_params::{dynamic_pallet_params, dynamic_params},
    ord_parameter_types, parameter_types,
    traits::{
        fungible::ItemOf,
        fungibles::{Balanced, Credit},
        AsEnsureOriginWithArg, ConstU128, ConstU32, ConstU64, ConstU8, ConstUint,
        EnsureOriginWithArg, KeyOwnerProofSystem,
    },
    weights::{constants::WEIGHT_REF_TIME_PER_MILLIS, ConstantMultiplier, Weight, WeightMeter},
    BoundedVec,
};
use frame_system::{EnsureRoot, EnsureSignedBy};
use pallet_energy_broker::FixedPathAssetConverter;
use pallet_energy_fee::{CallFee, CustomFee};
use pallet_grandpa::AuthorityId as GrandpaId;
use pallet_reputation::{
    ReputationInterface, ReputationTier, RANKS_PER_TIER, REPUTATION_POINTS_PER_DAY,
};
// Frontier
use fp_account::EthereumSignature;
use pallet_nfts::PalletFeatures;
use sp_consensus_beefy::{
    ecdsa_crypto::AuthorityId as BeefyId,
    mmr::{BeefyDataProvider, MmrLeafVersion},
};
use vitreus_runtime_common::ExposureMultiplier;
use xcm::latest::prelude::{InteriorLocation, Junction};

pub use pallet_im_online::sr25519::AuthorityId as ImOnlineId;

pub use pallet_energy_generation::StakerStatus;
pub use pallet_nac_managing;
pub use pallet_privileges;
pub use pallet_reputation::ReputationPoint;

// A few exports that help ease life for downstream crates.
pub use frame_system::Call as SystemCall;
pub use pallet_balances::Call as BalancesCall;
pub use pallet_timestamp::Call as TimestampCall;

pub use pallet_sudo::Call as SudoCall;
pub use parachains_paras::Call as ParasCall;
pub use paras_sudo_wrapper::Call as ParasSudoWrapperCall;

pub use apis::RuntimeApi;
pub use evm::TransactionConverter;

mod apis;
mod energy;
mod evm;
pub mod genesis_config_presets;
mod governance;
pub mod migrations;
mod treasury;
mod weights;
mod xcm_config;

#[cfg(feature = "testnet-runtime")]
mod launchpad;

#[cfg(test)]
mod tests;

use governance::{
    CouncilCollective, RootOrCouncilAtLeast, RootOrCouncilMoreThan,
    RootOrTechnicalCommitteeMoreThan, TechnicalCollective,
};

// `#[sp_version::runtime_version]` bakes `spec_name` into the wasm section and accepts only a
// string literal, so each network has its own literal. The remaining fields are supplied once.
macro_rules! decl_runtime_version {
    ($($fields:tt)*) => {
        #[cfg(feature = "mainnet-runtime")]
        #[sp_version::runtime_version]
        pub const VERSION: RuntimeVersion = RuntimeVersion {
            spec_name: sp_runtime::Cow::Borrowed("vitreus-power-plant"),
            $($fields)*
        };

        #[cfg(feature = "testnet-runtime")]
        #[sp_version::runtime_version]
        pub const VERSION: RuntimeVersion = RuntimeVersion {
            spec_name: sp_runtime::Cow::Borrowed("vitreus-power-plant-testnet"),
            $($fields)*
        };
    };
}

/// Type of block number.
pub type BlockNumber = u32;

/// Alias to 512-bit hash when used in the context of a transaction signature on the chain.
pub type Signature = EthereumSignature;

/// Some way of identifying an account on the chain. We intentionally make it equivalent
/// to the public key of our transaction signing scheme.
pub type AccountId = <<Signature as Verify>::Signer as IdentifyAccount>::AccountId;

/// The type for looking up accounts. We don't expect more than 4 billion of them, but you
/// never know...
pub type AccountIndex = u32;

/// Index of a transaction in the chain.
pub type Nonce = u32;

/// Balance of an account.
pub type Balance = u128;

/// Energy of an account.
pub type Energy = Balance;

/// Index of a transaction in the chain.
pub type Index = u32;

/// A hash of some data used by the chain.
pub type Hash = H256;

/// Digest item type.
pub type DigestItem = generic::DigestItem;

/// Asset ID.
pub type AssetId = u128;

/// Maps the `u32` benchmark seed to production `Compact<u128>` (`()` only covers `Compact<u32>`).
#[cfg(feature = "runtime-benchmarks")]
pub struct AssetsBenchmarkHelper;
#[cfg(feature = "runtime-benchmarks")]
impl pallet_assets::BenchmarkHelper<Compact<AssetId>, ()> for AssetsBenchmarkHelper {
    fn create_asset_id_parameter(id: u32) -> Compact<AssetId> {
        Compact(id.into())
    }

    fn create_reserve_id_parameter(_id: u32) {}
}

/// Opaque types. These are used by the CLI to instantiate machinery that don't need to know
/// the specifics of the runtime. They can then be made to be agnostic over specific formats
/// of data like extrinsics, allowing for them to continue syncing the network through upgrades
/// to even the core data structures.
pub mod opaque {
    use super::*;

    pub use sp_runtime::OpaqueExtrinsic as UncheckedExtrinsic;

    /// Opaque block header type.
    pub type Header = generic::Header<BlockNumber, BlakeTwo256>;
    /// Opaque block type.
    pub type Block = generic::Block<Header, UncheckedExtrinsic>;
    /// Opaque block identifier type.
    pub type BlockId = generic::BlockId<Block>;

    impl_opaque_keys! {
        pub struct SessionKeys {
            pub grandpa: Grandpa,
            pub babe: Babe,
            pub im_online: ImOnline,
            pub para_validator: Initializer,
            pub para_assignment: ParaSessionInfo,
            pub authority_discovery: AuthorityDiscovery,
            pub beefy: Beefy,
        }
    }
}

/// The BABE epoch configuration at genesis.
pub const BABE_GENESIS_EPOCH_CONFIG: sp_consensus_babe::BabeEpochConfiguration =
    sp_consensus_babe::BabeEpochConfiguration {
        c: PRIMARY_PROBABILITY,
        allowed_slots: sp_consensus_babe::AllowedSlots::PrimaryAndSecondaryVRFSlots,
    };

// Each network gets its own `spec_name`, see `decl_runtime_version!` above.
decl_runtime_version! {
    impl_name: sp_runtime::Cow::Borrowed("vitreus-power-plant"),
    authoring_version: 1,
    spec_version: 217,
    impl_version: 0,
    apis: apis::RUNTIME_API_VERSIONS,
    transaction_version: 5,
    system_version: 1,
}

// Time measurmement primitive
pub type Moment = u64;

pub const MILLISECS_PER_BLOCK: Moment = 6000;
pub const SECS_PER_BLOCK: Moment = MILLISECS_PER_BLOCK / 1000;

pub const SLOT_DURATION: Moment = MILLISECS_PER_BLOCK;

// 1 in 4 blocks (on average, not counting collisions) will be primary BABE blocks.
pub const PRIMARY_PROBABILITY: (u64, u64) = (1, 4);

// NOTE: Currently it is not possible to change the epoch duration after the chain has started.
//       Attempting to do so will brick block production.
pub const EPOCH_DURATION_IN_BLOCKS: BlockNumber = prod_or_fast!(60 * MINUTES, 10 * MINUTES);
pub const EPOCH_DURATION_IN_SLOTS: u64 = {
    const SLOT_FILL_RATE: f64 = MILLISECS_PER_BLOCK as f64 / SLOT_DURATION as f64;

    (EPOCH_DURATION_IN_BLOCKS as f64 * SLOT_FILL_RATE) as u64
};

// Time is measured by number of blocks.
// 60_000 ms per minute / ms per block
pub const MINUTES: BlockNumber = 60_000 / (MILLISECS_PER_BLOCK as BlockNumber);
pub const HOURS: BlockNumber = MINUTES * 60;
pub const DAYS: BlockNumber = HOURS * 24;
pub const WEEKS: BlockNumber = DAYS * 7;
pub const MONTHS: BlockNumber = YEARS / 12;
pub const YEARS: BlockNumber = 36525 * (DAYS / 100);

/// The version information used to identify this runtime when compiled natively.
#[cfg(feature = "std")]
pub fn native_version() -> sp_version::NativeVersion {
    sp_version::NativeVersion { runtime_version: VERSION, can_author_with: Default::default() }
}

const NORMAL_DISPATCH_RATIO: Perbill = Perbill::from_percent(75);
/// We allow for 2000ms of compute with a 3 second average block time.
pub const WEIGHT_MILLISECS_PER_BLOCK: u64 = 2000;
pub const MAXIMUM_BLOCK_WEIGHT: Weight =
    Weight::from_parts(WEIGHT_MILLISECS_PER_BLOCK * WEIGHT_REF_TIME_PER_MILLIS, u64::MAX);
// 5 mb
pub const MAXIMUM_BLOCK_LENGTH: u32 = 5 * 1024 * 1024;

pub mod vtrs {
    use super::*;
    pub const UNITS: Balance = 1_000_000_000_000_000_000;
    pub const FEMTO_VTRS: Balance = 1_000;
    pub const PICO_VTRS: Balance = 1_000 * FEMTO_VTRS;
    pub const NANO_VTRS: Balance = 1_000 * PICO_VTRS;
    pub const MICRO_VTRS: Balance = 1_000 * NANO_VTRS;
    pub const MILLI_VTRS: Balance = 1_000 * MICRO_VTRS;
}
pub use vtrs::*;

pub mod vnrg {
    use super::*;
    pub const UNITS: Balance = 1_000_000_000_000_000_000;
}

/// VTRS amount treated as one US dollar when pricing deposits.
pub const DOLLARS: Balance = 200 * UNITS;
pub const CENTS: Balance = DOLLARS / 100;
pub const MILLICENTS: Balance = CENTS / 1_000;

pub const fn deposit(items: u32, bytes: u32) -> Balance {
    items as Balance * 20 * CENTS + (bytes as Balance) * MILLICENTS
}

parameter_types! {
    pub const VNRG: AssetId = 0; // Energy
    pub const SNRG: AssetId = 1; // Static Energy
    pub const LNRG: AssetId = 2; // Liquid Energy
}

type EnergyAsset = ItemOf<Assets, VNRG, AccountId>;
type StaticEnergyAsset = ItemOf<Assets, SNRG, AccountId>;
type LiquidEnergyAsset = ItemOf<Assets, LNRG, AccountId>;

parameter_types! {
    pub const Version: RuntimeVersion = VERSION;
    pub const BlockHashCount: BlockNumber = 256;
    pub BlockWeights: frame_system::limits::BlockWeights = frame_system::limits::BlockWeights
        ::with_sensible_defaults(MAXIMUM_BLOCK_WEIGHT, NORMAL_DISPATCH_RATIO);
    pub BlockLength: frame_system::limits::BlockLength = frame_system::limits::BlockLength
        ::max_with_normal_ratio(MAXIMUM_BLOCK_LENGTH, NORMAL_DISPATCH_RATIO);
    pub const SS58Prefix: u16 = 1943;
}

/// XCM entry points blocked by the `BaseCallFilter` below (as the `EverythingBut` exclusion set),
/// locked down alongside `send`/`execute` in the XCM config. Simple transfer/teleport extrinsics
/// are unaffected.
pub struct BlockedCalls;
impl frame_support::traits::Contains<RuntimeCall> for BlockedCalls {
    fn contains(call: &RuntimeCall) -> bool {
        matches!(
            call,
            RuntimeCall::XcmPallet(pallet_xcm::Call::transfer_assets_using_type_and_then { .. })
        )
    }
}

// Configure FRAME pallets to include in runtime.
#[derive_impl(frame_system::config_preludes::RelayChainDefaultConfig)]
impl frame_system::Config for Runtime {
    /// The ubiquitous event type.
    type RuntimeEvent = RuntimeEvent;
    /// The basic call filter to use in dispatchable.
    type BaseCallFilter = frame_support::traits::EverythingBut<BlockedCalls>;
    /// Block & extrinsics weights: base values and limits.
    type BlockWeights = BlockWeights;
    /// The maximum length of a block (in bytes).
    type BlockLength = BlockLength;
    /// The ubiquitous origin type.
    type RuntimeOrigin = RuntimeOrigin;
    /// The aggregated dispatch type that is available for extrinsics.
    type RuntimeCall = RuntimeCall;
    /// The aggregated RuntimeTask type.
    type RuntimeTask = RuntimeTask;
    /// This stores the number of previous transactions associated with a sender account.
    type Nonce = Nonce;
    /// The type for hashing blocks and tries.
    type Hash = Hash;
    /// The hashing algorithm used.
    type Hashing = BlakeTwo256;
    /// The identifier used to distinguish between accounts.
    type AccountId = AccountId;
    /// The lookup mechanism to get account ID from whatever is passed in dispatchers.
    type Lookup = IdentityLookup<AccountId>;
    type Block = Block;
    /// Maximum number of block number to block hash mappings to keep (oldest pruned first).
    type BlockHashCount = BlockHashCount;
    /// The weight of database operations that the runtime can invoke.
    type DbWeight = RuntimeDbWeight;
    /// Version of the runtime.
    type Version = Version;
    /// Converts a module to the index of the module in `construct_runtime!`.
    ///
    /// This type is being generated by `construct_runtime!`.
    type PalletInfo = PalletInfo;
    /// The data to be stored in an account.
    type AccountData = pallet_balances::AccountData<Balance>;
    /// What to do if a new account is created.
    type OnNewAccount = NacManaging;
    /// What to do if an account is fully reaped from the system.
    type OnKilledAccount = Reputation;
    /// Weight information for the extrinsics of this pallet.
    type SystemWeightInfo = ();
    /// This is used as an identifier of the chain. 42 is the generic substrate prefix.
    type SS58Prefix = SS58Prefix;
    /// The set code logic, just the default since we're not a parachain.
    type OnSetCode = ();
    /// The maximum number of consumers allowed on a single account.
    type MaxConsumers = ConstU32<16>;
}

parameter_types! {
    // NOTE: Currently it is not possible to change the epoch duration after the chain has started.
    //       Attempting to do so will brick block production.
    pub const EpochDuration: u64 = EPOCH_DURATION_IN_SLOTS;
    pub const ExpectedBlockTime: Moment = MILLISECS_PER_BLOCK;
    pub const ReportLongevity: u64 = 24 * 28 * 6 * EpochDuration::get();
        // BondingDuration::get() as u64 * SessionsPerEra::get() as u64 * EpochDuration::get();
    pub const MaxAuthorities: u32 = 10_000;
    /// Used only to weigh equivocation reports. Nothing limits a validator's cooperators to it.
    pub const MaxCooperatorsPerValidator: u32 = 256;
}

impl pallet_babe::Config for Runtime {
    type EpochDuration = EpochDuration;
    type ExpectedBlockTime = ExpectedBlockTime;
    type EpochChangeTrigger = pallet_babe::ExternalTrigger;
    type DisabledValidators = Session;
    type WeightInfo = ();
    type MaxAuthorities = MaxAuthorities;
    type MaxNominators = MaxCooperatorsPerValidator;
    type KeyOwnerProof =
        <Historical as KeyOwnerProofSystem<(KeyTypeId, pallet_babe::AuthorityId)>>::Proof;
    type EquivocationReportSystem =
        pallet_babe::EquivocationReportSystem<Self, Offences, Historical, ReportLongevity>;
}

impl pallet_grandpa::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type WeightInfo = ();
    type MaxAuthorities = MaxAuthorities;
    type MaxNominators = MaxCooperatorsPerValidator;
    type MaxSetIdSessionEntries = ConstU64<168>;
    type KeyOwnerProof = <Historical as KeyOwnerProofSystem<(KeyTypeId, GrandpaId)>>::Proof;
    type EquivocationReportSystem =
        pallet_grandpa::EquivocationReportSystem<Self, Offences, Historical, ReportLongevity>;
}

parameter_types! {
    pub const MinimumPeriod: u64 = SLOT_DURATION / 2;
}

impl pallet_timestamp::Config for Runtime {
    /// A timestamp: milliseconds since the unix epoch.
    type Moment = Moment;
    type OnTimestampSet = Babe;
    type MinimumPeriod = MinimumPeriod;
    type WeightInfo = ();
}

const EXISTENTIAL_DEPOSIT: u128 = 100 * MICRO_VTRS;

parameter_types! {
    pub const ExistentialDeposit: u128 = EXISTENTIAL_DEPOSIT;
    // For weight estimation, we assume that the most locks on an individual account will be 50.
    // This number may need to be adjusted in the future if this assumption no longer holds true.
    pub const MaxLocks: u32 = 50;
    pub const MaxReserves: u32 = 50;
    pub const MaxFreezes: u32 = 8;
    pub const MaxHolds: u32 = 2;
}

impl pallet_balances::Config for Runtime {
    /// The ubiquitous event type.
    type RuntimeEvent = RuntimeEvent;
    type RuntimeHoldReason = RuntimeHoldReason;
    type RuntimeFreezeReason = RuntimeFreezeReason;
    type WeightInfo = pallet_balances::weights::SubstrateWeight<Runtime>;
    /// The type for recording an account's balance.
    type Balance = Balance;
    type DustRemoval = ();
    type ExistentialDeposit = ExistentialDeposit;
    type AccountStore = System;
    type ReserveIdentifier = [u8; 8];
    type FreezeIdentifier = RuntimeFreezeReason;
    type MaxLocks = MaxLocks;
    type MaxReserves = MaxReserves;
    type MaxFreezes = MaxFreezes;
    type DoneSlashHandler = ();
}

parameter_types! {
    pub const AssetDeposit: Balance = 100; // The deposit required to create an asset
    pub const AssetAccountDeposit: Balance = 10;
    pub const ApprovalDeposit: Balance = EXISTENTIAL_DEPOSIT;
    pub const AssetsStringLimit: u32 = 50;
    pub const MetadataDepositBase: Balance = 100;
    pub const MetadataDepositPerByte: Balance = 2;
}

/// Lets an asset be created only with an id that fits `u32`, whichever call or pallet creates
/// it. A rejected creation fails with `CallbackFailed`.
pub struct AssetIdsWithinU32;
impl pallet_assets::AssetsCallback<AssetId, AccountId> for AssetIdsWithinU32 {
    fn created(id: &AssetId, _owner: &AccountId) -> Result<(), ()> {
        frame_support::ensure!(*id <= AssetId::from(u32::MAX), ());
        Ok(())
    }
}

impl pallet_assets::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type Balance = Balance;
    type RemoveItemsLimit = ConstU32<500>;
    type AssetId = AssetId;
    type AssetIdParameter = Compact<AssetId>;
    type Currency = Balances;
    #[cfg(feature = "mainnet-runtime")]
    type CreateOrigin = frame_system::EnsureNever<AccountId>;
    #[cfg(feature = "testnet-runtime")]
    type CreateOrigin = AsEnsureOriginWithArg<frame_system::EnsureSigned<AccountId>>;
    type ForceOrigin = EnsureRoot<AccountId>;
    type AssetDeposit = AssetDeposit;
    type AssetAccountDeposit = AssetAccountDeposit;
    type MetadataDepositBase = MetadataDepositBase;
    type MetadataDepositPerByte = MetadataDepositPerByte;
    type ApprovalDeposit = ApprovalDeposit;
    type StringLimit = AssetsStringLimit;
    type Freezer = AssetsFreezer;
    type Holder = ();
    type Extra = ();
    type CallbackHandle = (AssetIdsWithinU32, evm::EvmRevertCode);
    type WeightInfo = pallet_assets::weights::SubstrateWeight<Runtime>;
    type ReserveData = ();
    #[cfg(feature = "runtime-benchmarks")]
    type BenchmarkHelper = AssetsBenchmarkHelper;
}

impl pallet_assets_freezer::Config for Runtime {
    type RuntimeFreezeReason = RuntimeFreezeReason;
    type RuntimeEvent = RuntimeEvent;
}

// The codec indices below are part of the storage keys and of the encoded `set_parameter` calls, so
// an index that ran on a network is never changed or reused.
#[dynamic_params(RuntimeParameters, pallet_parameters::Parameters::<Runtime>)]
pub mod dynamic_params {
    use super::*;

    #[dynamic_pallet_params]
    #[codec(index = 0)]
    pub mod treasury {
        /// The VTRS balance the treasury aims to maintain, in base units.
        ///
        /// Zero turns fee recycling off.
        #[codec(index = 0)]
        pub static TreasuryTargetBalance: Balance = 100_000_000 * UNITS;

        /// The share of fees recycled to the treasury when it holds its target balance.
        #[codec(index = 1)]
        pub static FeeRecyclingBaseRate: Permill = Permill::from_percent(12);

        /// How much the recycled share grows when the treasury is empty.
        ///
        /// The share changes linearly with the treasury balance and equals the base rate at the
        /// target balance.
        #[codec(index = 2)]
        pub static FeeRecyclingScalingFactor: Permill = Permill::from_percent(2);
    }

    #[dynamic_pallet_params]
    #[codec(index = 1)]
    pub mod evm {
        /// The accounts that can create EVM contracts on mainnet.
        #[codec(index = 0)]
        pub static ContractDeployers: BoundedVec<H160, ConstU32<32>> = BoundedVec::new();
    }
}

#[cfg(feature = "runtime-benchmarks")]
impl Default for RuntimeParameters {
    fn default() -> Self {
        RuntimeParameters::Treasury(dynamic_params::treasury::Parameters::TreasuryTargetBalance(
            dynamic_params::treasury::TreasuryTargetBalance,
            Some(100_000_000 * UNITS),
        ))
    }
}

/// Decides who can set each of the [`dynamic_params`].
pub struct ParametersAdminOrigin;
impl EnsureOriginWithArg<RuntimeOrigin, RuntimeParametersKey> for ParametersAdminOrigin {
    type Success = ();

    fn try_origin(
        origin: RuntimeOrigin,
        key: &RuntimeParametersKey,
    ) -> Result<Self::Success, RuntimeOrigin> {
        match key {
            RuntimeParametersKey::Treasury(_) => EnsureRoot::<AccountId>::try_origin(origin, key),
            RuntimeParametersKey::Evm(dynamic_params::evm::ParametersKey::ContractDeployers(_)) => {
                RootOrTechnicalCommitteeMoreThan::<1, 2>::try_origin(origin, key).map(|_| ())
            },
        }
    }

    #[cfg(feature = "runtime-benchmarks")]
    fn try_successful_origin(_key: &RuntimeParametersKey) -> Result<RuntimeOrigin, ()> {
        Ok(RuntimeOrigin::root())
    }
}

impl pallet_parameters::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type RuntimeParameters = RuntimeParameters;
    type AdminOrigin = ParametersAdminOrigin;
    type WeightInfo = ();
}

impl pallet_reputation::Config for Runtime {
    type WeightInfo = ();
}

use pallet_energy_generation::StashOf;

impl pallet_session::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type ValidatorId = AccountId;
    type ValidatorIdOf = StashOf<Runtime>;
    type ShouldEndSession = Babe;
    type NextSessionRotation = Babe;
    type SessionManager = pallet_session::historical::NoteHistoricalRoot<Self, EnergyGeneration>;
    type SessionHandler = <opaque::SessionKeys as OpaqueKeys>::KeyTypeIdProviders;
    type Keys = opaque::SessionKeys;
    type WeightInfo = ();
    // Energy generation disables validators itself, through `disable_index`, which bypasses
    // this strategy. It takes effect only on `report_offence`, which nothing here calls, and
    // matches energy generation's rule if something starts to.
    type DisablingStrategy = pallet_session::disabling::UpToLimitDisablingStrategy;
    type Currency = Balances;
    type KeyDeposit = ();
}

impl pallet_session::historical::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type FullIdentification = pallet_energy_generation::Exposure<AccountId, Balance>;
    type FullIdentificationOf = pallet_energy_generation::ExposureOf<Runtime>;
}

impl pallet_authorship::Config for Runtime {
    type FindAuthor = pallet_session::FindAccountFromAuthorIndex<Self, Babe>;
    type EventHandler = (EnergyGeneration, ImOnline);
}

impl pallet_offences::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type IdentificationTuple = pallet_session::historical::IdentificationTuple<Self>;
    type OnOffenceHandler = EnergyGeneration;
}

impl pallet_authority_discovery::Config for Runtime {
    type MaxAuthorities = MaxAuthorities;
}

parameter_types! {
    pub const ImOnlineUnsignedPriority: TransactionPriority = TransactionPriority::MAX;
    pub const MaxKeys: u32 = 10_000;
    pub const MaxPeerInHeartbeats: u32 = 10_000;
}

impl<C> frame_system::offchain::CreateTransactionBase<C> for Runtime
where
    RuntimeCall: From<C>,
{
    type RuntimeCall = RuntimeCall;
    type Extrinsic = UncheckedExtrinsic;
}

impl<C> frame_system::offchain::CreateBare<C> for Runtime
where
    RuntimeCall: From<C>,
{
    fn create_bare(call: RuntimeCall) -> UncheckedExtrinsic {
        UncheckedExtrinsic::new_bare(call)
    }
}

impl pallet_im_online::Config for Runtime {
    type AuthorityId = ImOnlineId;
    type MaxKeys = MaxKeys;
    type MaxPeerInHeartbeats = MaxPeerInHeartbeats;
    type RuntimeEvent = RuntimeEvent;
    type ValidatorSet = Historical;
    type NextSessionRotation = Babe;
    type ReportUnresponsiveness = pallet_energy_generation::ChillOnOffence<Runtime, Offences>;
    type UnsignedPriority = ImOnlineUnsignedPriority;
    type WeightInfo = pallet_im_online::weights::SubstrateWeight<Runtime>;
}

parameter_types! {
    pub const BeefySetIdSessionEntries: u32 = BondingDuration::get() * SessionsPerEra::get();
}

impl pallet_beefy::Config for Runtime {
    type BeefyId = BeefyId;
    type MaxAuthorities = MaxAuthorities;
    type MaxNominators = MaxCooperatorsPerValidator;
    type MaxSetIdSessionEntries = BeefySetIdSessionEntries;
    type OnNewValidatorSet = MmrLeaf;
    type WeightInfo = ();
    type KeyOwnerProof = <Historical as KeyOwnerProofSystem<(KeyTypeId, BeefyId)>>::Proof;
    type EquivocationReportSystem =
        pallet_beefy::EquivocationReportSystem<Self, Offences, Historical, ReportLongevity>;
    type AncestryHelper = MmrLeaf;
}

mod mmr {
    use super::Runtime;
    pub use pallet_mmr::primitives::*;

    pub type Leaf = <<Runtime as pallet_mmr::Config>::LeafData as LeafDataProvider>::LeafData;
    pub type Hashing = <Runtime as pallet_mmr::Config>::Hashing;
}

impl pallet_mmr::Config for Runtime {
    const INDEXING_PREFIX: &'static [u8] = mmr::INDEXING_PREFIX;
    type Hashing = Keccak256;
    type OnNewRoot = pallet_beefy_mmr::DepositBeefyDigest<Runtime>;
    type WeightInfo = ();
    type LeafData = pallet_beefy_mmr::Pallet<Runtime>;
    type BlockHashProvider = pallet_mmr::DefaultBlockHashProvider<Runtime>;
    #[cfg(feature = "runtime-benchmarks")]
    type BenchmarkHelper = parachains_paras::benchmarking::mmr_setup::MmrSetup<Runtime>;
}

pub struct ParasProvider;
impl BeefyDataProvider<H256> for ParasProvider {
    fn extra_data() -> H256 {
        let mut para_heads: Vec<(u32, Vec<u8>)> = parachains_paras::Parachains::<Runtime>::get()
            .into_iter()
            .filter_map(|id| {
                parachains_paras::Heads::<Runtime>::get(id).map(|head| (id.into(), head.0))
            })
            .collect();
        para_heads.sort();
        binary_merkle_tree::merkle_root::<mmr::Hashing, _>(
            para_heads.into_iter().map(|pair| pair.encode()),
        )
    }
}

impl pallet_beefy_mmr::Config for Runtime {
    type LeafVersion = LeafVersion;
    type BeefyAuthorityToMerkleLeaf = pallet_beefy_mmr::BeefyEcdsaToEthereum;
    type LeafExtra = H256;
    type BeefyDataProvider = ParasProvider;
    type WeightInfo = ();
}

parameter_types! {
    /// Version of the produced MMR leaf.
    ///
    /// The version consists of two parts;
    /// - `major` (3 bits)
    /// - `minor` (5 bits)
    ///
    /// `major` should be updated only if decoding the previous MMR Leaf format from the payload
    /// is not possible (i.e. backward incompatible change).
    /// `minor` should be updated if fields are added to the previous MMR Leaf, which given SCALE
    /// encoding does not prevent old leafs from being decoded.
    ///
    /// Hence we expect `major` to be changed really rarely (think never).
    /// See [`MmrLeafVersion`] type documentation for more details.
    pub LeafVersion: MmrLeafVersion = MmrLeafVersion::new(0, 0);
}

// it takes a month to become a validator from 0
pub const VALIDATOR_REPUTATION_THRESHOLD: ReputationPoint =
    ReputationPoint::new(REPUTATION_POINTS_PER_DAY.0 * 30);
// it takes a month to become a collaborative validator from 0
pub const COLLABORATIVE_VALIDATOR_REPUTATION_THRESHOLD: ReputationPoint =
    ReputationPoint::new(REPUTATION_POINTS_PER_DAY.0 * 30);

parameter_types! {
    pub const SessionsPerEra: SessionIndex = prod_or_fast!(4, 1);
    pub const BondingDuration: EraIndex = prod_or_fast!(42, 5);
    pub const SlashDeferDuration: EraIndex = prod_or_fast!(36, 0);
    pub const MaxCooperations: u32 = 16;
    pub const HistoryDepth: u32 = 84;
    pub const MaxUnlockingChunks: u32 = 64;
    // it takes a month to become a validator from 0
    pub const ValidatorReputationTier: ReputationTier = ReputationTier::Vanguard(1);
    // it takes a month to become a collaborative validator from 0
    pub const CollaborativeValidatorReputationTier: ReputationTier = ReputationTier::Vanguard(1);
}

pub struct ReputationExposureMultiplier;

impl Convert<&ReputationTier, FixedU64> for ReputationExposureMultiplier {
    fn convert(k: &ReputationTier) -> FixedU64 {
        match k {
            ReputationTier::Vanguard(2) => FixedU64::from_rational(2, 100),
            ReputationTier::Vanguard(3) => FixedU64::from_rational(4, 100),
            ReputationTier::Trailblazer(0) => FixedU64::from_rational(5, 100),
            ReputationTier::Trailblazer(1) => FixedU64::from_rational(8, 100),
            ReputationTier::Trailblazer(2) => FixedU64::from_rational(10, 100),
            ReputationTier::Trailblazer(3) => FixedU64::from_rational(12, 100),
            ReputationTier::Ultramodern(0) => FixedU64::from_rational(13, 100),
            ReputationTier::Ultramodern(1) => FixedU64::from_rational(16, 100),
            ReputationTier::Ultramodern(2) => FixedU64::from_rational(18, 100),
            ReputationTier::Ultramodern(3) => FixedU64::from_rational(20, 100),
            ReputationTier::Ultramodern(rank) => {
                let additional_percentage = rank.saturating_sub(RANKS_PER_TIER);
                FixedU64::from_rational(20_u8.saturating_add(additional_percentage).into(), 100)
            },
            // includes unhandled cases
            _ => FixedU64::zero(),
        }
    }
}

impl ExposureMultiplier<AccountId> for ReputationExposureMultiplier {
    fn bonus_part(account_id: &AccountId) -> FixedU64 {
        Reputation::reputation(account_id)
            .tier()
            .map(|tier| Self::convert(&tier))
            .unwrap_or_default()
    }
}

pub struct EnergyGenerationBenchmarkConfig;
impl pallet_energy_generation::BenchmarkingConfig for EnergyGenerationBenchmarkConfig {
    type MaxValidators = ConstU32<1000>;
    type MaxCooperators = ConstU32<1000>;
}

impl pallet_energy_generation::Config for Runtime {
    type AdminOrigin = RootOrCouncilAtLeast<3, 4>;
    type BenchmarkingConfig = EnergyGenerationBenchmarkConfig;
    type BondingDuration = BondingDuration;
    type CollaborativeValidatorReputationTier = CollaborativeValidatorReputationTier;
    type ValidatorReputationTier = ValidatorReputationTier;
    type EnergyAsset = LiquidEnergyAsset;
    type EraEnergyRateCalculator = DynamicEnergy;
    type HistoryDepth = HistoryDepth;
    type MaxCooperations = MaxCooperations;
    type MaxCooperatorRewardedPerValidator = ConstU32<128>;
    type MaxUnlockingChunks = MaxUnlockingChunks;
    type EventListeners = ();
    // The order matters. The treasury sells what is left of the closing session's payout quota,
    // so its sale counts towards that session. The broker then updates its capacity and burns the
    // surplus, and dynamic-energy closes the session: it calculates the rate from the warehouse
    // fill after the burn and opens the next payout quota.
    type SessionChangeListeners = (TreasuryExtension, EnergyBroker, DynamicEnergy);
    type Reward = ();
    type RuntimeHoldReason = RuntimeHoldReason;
    type SessionInterface = Self;
    type ReputationInterface = Reputation;
    type SessionsPerEra = SessionsPerEra;
    type DisablingStrategy = pallet_energy_generation::UpToLimitDisablingStrategy;
    type Slash = ResolveTo<pallet_treasury::TreasuryAccountId<Runtime>, Balances>;
    type SlashDeferDuration = SlashDeferDuration;
    type StakeBalance = Balance;
    type StakeCurrency = Balances;
    type ValidatorNacLevel = NacManaging;
    type ValidatorExposureMultiplier = ReputationExposureMultiplier;
    type CooperatorExposureMultiplier = ();
    type OnVipMembershipHandler = Privileges;
    type ThisWeightInfo = ();
    type UnixTime = Timestamp;
}

parameter_types! {
    // Setting this to value > 0 would break nac-managing
    pub const CollectionDeposit: Balance = 0;
    // Setting this to value > 0 would break nac-managing
    pub const ItemDeposit: Balance = 0;
    pub const KeyLimit: u32 = 32;
    pub const ValueLimit: u32 = 256;
    pub const ApprovalsLimit: u32 = 20;
    pub const ItemAttributesApprovalsLimit: u32 = 20;
    pub const MaxTips: u32 = 10;
    pub const MaxDeadlineDuration: BlockNumber = 12 * 30 * DAYS;
    pub const MaxAttributesPerCall: u32 = 10;
    pub Features: PalletFeatures = PalletFeatures::all_enabled();
}

pub type CollectionId = u32;
pub type ItemId = u32;

impl pallet_nfts::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type BlockNumberProvider = System;
    type CollectionId = CollectionId;
    type ItemId = ItemId;
    type Currency = Balances;
    type ForceOrigin = EnsureRoot<AccountId>;
    #[cfg(feature = "mainnet-runtime")]
    type CreateOrigin = frame_system::EnsureNever<AccountId>;
    #[cfg(feature = "testnet-runtime")]
    type CreateOrigin = AsEnsureOriginWithArg<frame_system::EnsureSigned<AccountId>>;
    type Locker = ();
    type CollectionDeposit = CollectionDeposit;
    type ItemDeposit = ItemDeposit;
    type MetadataDepositBase = MetadataDepositBase;
    type AttributeDepositBase = MetadataDepositBase;
    type DepositPerByte = MetadataDepositPerByte;
    type StringLimit = AssetsStringLimit;
    type KeyLimit = KeyLimit;
    type ValueLimit = ValueLimit;
    type ApprovalsLimit = ();
    type ItemAttributesApprovalsLimit = ();
    type MaxTips = ();
    type MaxDeadlineDuration = ();
    type MaxAttributesPerCall = ();
    type Features = ();
    type OffchainSignature = Signature;
    type OffchainPublic = <Signature as Verify>::Signer;
    #[cfg(feature = "runtime-benchmarks")]
    type Helper = NftsBenchmarkHelper;
    type WeightInfo = pallet_nfts::weights::SubstrateWeight<Runtime>;
}

#[cfg(feature = "runtime-benchmarks")]
const NFTS_BENCH_KEY_TYPE: sp_core::crypto::KeyTypeId = sp_core::crypto::KeyTypeId(*b"nftb");

/// Ethereum keys for NFT benchmarks (`()` is sr25519/`AccountId32` only).
/// Signs `keccak_256(message)` via `ecdsa_sign_prehashed`; looks up the keystore key by address.
#[cfg(feature = "runtime-benchmarks")]
pub struct NftsBenchmarkHelper;
#[cfg(feature = "runtime-benchmarks")]
impl
    pallet_nfts::BenchmarkHelper<
        CollectionId,
        ItemId,
        fp_account::EthereumSigner,
        AccountId,
        Signature,
    > for NftsBenchmarkHelper
{
    fn collection(i: u16) -> CollectionId {
        i.into()
    }
    fn item(i: u16) -> ItemId {
        i.into()
    }
    fn signer() -> (fp_account::EthereumSigner, AccountId) {
        let public = sp_io::crypto::ecdsa_generate(NFTS_BENCH_KEY_TYPE, None);
        let signer = fp_account::EthereumSigner::from(public);
        (signer, signer.into_account())
    }
    fn sign(signer: &fp_account::EthereumSigner, message: &[u8]) -> Signature {
        let public = sp_io::crypto::ecdsa_public_keys(NFTS_BENCH_KEY_TYPE)
            .into_iter()
            .find(|pk| fp_account::EthereumSigner::from(*pk) == *signer)
            .expect("signer() generated this key in the benchmark keystore");
        let hash = sp_io::hashing::keccak_256(message);
        let signature = sp_io::crypto::ecdsa_sign_prehashed(NFTS_BENCH_KEY_TYPE, &public, &hash)
            .expect("keystore holds the key it just returned");
        EthereumSignature::new(signature)
    }
}

parameter_types! {
    pub const NftCollectionId: CollectionId = 0;
    pub const VIPPCollectionId: CollectionId = 1;
}

impl pallet_nac_managing::Config for Runtime {
    type Nfts = Nfts;
    type CollectionId = CollectionId;
    type ItemId = ItemId;
    type KeyLimit = ConstU32<50>;
    type ValueLimit = ConstU32<50>;
    type AdminOrigin = EnsureRoot<Self::AccountId>;
    type WeightInfo = pallet_nac_managing::weights::SubstrateWeight<Runtime>;
    type Currency = Balances;
    type ReputationInterface = Reputation;
    type OnVIPPChanged = Privileges;
    type NftCollectionId = NftCollectionId;
    type VIPPCollectionId = VIPPCollectionId;
}

parameter_types! {
    pub const PrivilegesPalletId: PalletId = PalletId(*b"py/prvlg");
}

impl pallet_privileges::Config for Runtime {
    type Currency = Balances;
    type UnixTime = Timestamp;
    type PalletId = PrivilegesPalletId;
    type WeightInfo = pallet_privileges::weights::SubstrateWeight<Runtime>;
}

parameter_types! {
    pub const TransactionByteFee: Balance = 1;
    pub const TransactionPicosecondFee: Balance = 8;
}

impl pallet_transaction_payment::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type OnChargeTransaction = EnergyFee;
    type WeightToFee = ConstantMultiplier<Balance, TransactionPicosecondFee>;
    type LengthToFee = ConstantMultiplier<Balance, TransactionByteFee>;
    type FeeMultiplierUpdate = EnergyFee;
    type OperationalFeeMultiplier = ConstU8<5>;
    type WeightInfo = pallet_transaction_payment::weights::SubstrateWeight<Runtime>;
}

impl pallet_asset_rate::Config for Runtime {
    type WeightInfo = pallet_asset_rate::weights::SubstrateWeight<Runtime>;
    type RuntimeEvent = RuntimeEvent;
    type CreateOrigin = RootOrCouncilMoreThan<1, 2>;
    type RemoveOrigin = RootOrCouncilMoreThan<1, 2>;
    type UpdateOrigin = RootOrCouncilMoreThan<1, 2>;
    type Currency = Balances;
    type AssetKind = AssetId;
    #[cfg(feature = "runtime-benchmarks")]
    type BenchmarkHelper = ();
}

pub type PoolAssetsInstance = pallet_assets::Instance1;
impl pallet_assets::Config<PoolAssetsInstance> for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type Balance = Balance;
    type RemoveItemsLimit = ConstU32<500>;
    type AssetId = AssetId;
    type AssetIdParameter = Compact<AssetId>;
    type Currency = Balances;
    type CreateOrigin = AsEnsureOriginWithArg<EnsureSignedBy<AssetConversionOrigin, AccountId>>;
    type ForceOrigin = EnsureRoot<AccountId>;
    // Deposits are zero because creation/admin is limited to Asset Conversion pallet.
    type AssetDeposit = ConstU128<0>;
    type AssetAccountDeposit = ConstU128<0>;
    type MetadataDepositBase = ConstU128<0>;
    type MetadataDepositPerByte = ConstU128<0>;
    type ApprovalDeposit = ApprovalDeposit;
    type StringLimit = AssetsStringLimit;
    type Freezer = ();
    type Holder = ();
    type Extra = ();
    type CallbackHandle = ();
    type WeightInfo = pallet_assets::weights::SubstrateWeight<Runtime>;
    type ReserveData = ();
    #[cfg(feature = "runtime-benchmarks")]
    type BenchmarkHelper = AssetsBenchmarkHelper;
}

pub type NativeOrAssetId = frame_support::traits::fungible::NativeOrWithId<AssetId>;

pub type NativeAndAssets = frame_support::traits::fungible::UnionOf<
    Balances,
    Assets,
    frame_support::traits::fungible::NativeFromLeft,
    NativeOrAssetId,
    AccountId,
>;

parameter_types! {
    pub const AssetConversionPalletId: PalletId = PalletId(*b"py/ascon");
    pub const SwapFee: u32 = 10; // 1%
    pub const NativeAsset: NativeOrAssetId = NativeOrAssetId::Native;
    pub const BurnedEnergySessionsCount: u32 = 84 * SessionsPerEra::get();
}

ord_parameter_types! {
    pub const AssetConversionOrigin: AccountId =
        AccountIdConversion::<AccountId>::into_account_truncating(&AssetConversionPalletId::get());
}

pub struct NativeToEnergyConverter;
impl FixedPathAssetConverter<Runtime> for NativeToEnergyConverter {
    const SOURCE: NativeOrAssetId = NativeOrAssetId::Native;
    const TARGET: NativeOrAssetId = NativeOrAssetId::WithId(VNRG::get());

    fn conversion_rate() -> Option<FixedU128> {
        DynamicEnergy::exchange_rate()
    }

    // The rate stays unset until the first session change.
    #[cfg(feature = "runtime-benchmarks")]
    fn ensure_successful() {
        pallet_dynamic_energy::ExchangeRate::<Runtime>::put(FixedU128::from_u32(1));
    }
}

pub struct LiquidEnergyToNativeConverter;
impl FixedPathAssetConverter<Runtime> for LiquidEnergyToNativeConverter {
    const SOURCE: NativeOrAssetId = NativeOrAssetId::WithId(LNRG::get());
    const TARGET: NativeOrAssetId = NativeOrAssetId::Native;

    // The exchange rate counts VNRG per VTRS, so a sale of LNRG takes its reciprocal.
    fn conversion_rate() -> Option<FixedU128> {
        DynamicEnergy::exchange_rate().and_then(FixedPointNumber::reciprocal)
    }

    /// The broker's VTRS, but no more than the payout quota of the session still allows.
    fn reducible_balance(broker: &AccountId) -> Balance {
        let reserve =
            Balances::reducible_balance(broker, Preservation::Preserve, Fortitude::Polite);
        DynamicEnergy::remaining_payout_quota().map_or(reserve, |quota| reserve.min(quota))
    }

    fn resolve(
        broker: &AccountId,
        credit: Credit<AccountId, NativeAndAssets>,
    ) -> Result<(), Credit<AccountId, NativeAndAssets>> {
        match Assets::deposit(VNRG::get(), broker, credit.peek(), Precision::Exact) {
            Ok(debt) => {
                drop(credit);
                drop(debt);
                Ok(())
            },
            Err(_) => Err(credit),
        }
    }

    #[cfg(feature = "runtime-benchmarks")]
    fn ensure_successful() {
        // Both directions read the same rate.
        NativeToEnergyConverter::ensure_successful();
        // With a quota, `reducible_balance` also reads the payout of the session so far.
        pallet_dynamic_energy::SessionPayoutQuota::<Runtime>::put(Balance::MAX);
    }
}

pub struct StaticEnergyToNativeConverter;
impl FixedPathAssetConverter<Runtime> for StaticEnergyToNativeConverter {
    const SOURCE: NativeOrAssetId = NativeOrAssetId::WithId(SNRG::get());
    const TARGET: NativeOrAssetId = NativeOrAssetId::Native;

    fn conversion_rate() -> Option<FixedU128> {
        pallet_asset_rate::ConversionRateToNative::<Runtime>::get(SNRG::get())
    }

    fn resolve(
        _broker: &AccountId,
        credit: Credit<AccountId, NativeAndAssets>,
    ) -> Result<(), Credit<AccountId, NativeAndAssets>> {
        drop(credit);
        Ok(())
    }

    #[cfg(feature = "runtime-benchmarks")]
    fn ensure_successful() {
        use frame_support::traits::tokens::ConversionFromAssetBalance;
        <AssetRate as ConversionFromAssetBalance<Balance, AssetId, Balance>>::ensure_successful(
            SNRG::get(),
        );
    }
}

pub struct LiquidEnergyToEnergyConverter;
impl FixedPathAssetConverter<Runtime> for LiquidEnergyToEnergyConverter {
    const SOURCE: NativeOrAssetId = NativeOrAssetId::WithId(LNRG::get());
    const TARGET: NativeOrAssetId = NativeOrAssetId::WithId(VNRG::get());

    fn swap_fee() -> Option<u32> {
        Some(0)
    }

    fn conversion_rate() -> Option<FixedU128> {
        Some(FixedU128::from_u32(1))
    }

    /// The output is minted, so it is unbounded.
    fn reducible_balance(_broker: &AccountId) -> Balance {
        Balance::MAX
    }

    fn withdraw(
        _broker: &AccountId,
        value: Balance,
    ) -> Result<Credit<AccountId, NativeAndAssets>, DispatchError> {
        Ok(NativeAndAssets::issue(Self::TARGET, value))
    }

    fn resolve(
        _broker: &AccountId,
        credit: Credit<AccountId, NativeAndAssets>,
    ) -> Result<(), Credit<AccountId, NativeAndAssets>> {
        drop(credit);
        Ok(())
    }

    // The rate is constant, and the converter reads no state.
    #[cfg(feature = "runtime-benchmarks")]
    fn ensure_successful() {}
}

pub struct StaticEnergyToEnergyConverter;
impl FixedPathAssetConverter<Runtime> for StaticEnergyToEnergyConverter {
    const SOURCE: NativeOrAssetId = NativeOrAssetId::WithId(SNRG::get());
    const TARGET: NativeOrAssetId = NativeOrAssetId::WithId(VNRG::get());

    fn swap_fee() -> Option<u32> {
        Some(0)
    }

    fn conversion_rate() -> Option<FixedU128> {
        Some(FixedU128::from_u32(1))
    }

    /// The output is minted, so it is unbounded.
    fn reducible_balance(_broker: &AccountId) -> Balance {
        Balance::MAX
    }

    fn withdraw(
        _broker: &AccountId,
        value: Balance,
    ) -> Result<Credit<AccountId, NativeAndAssets>, DispatchError> {
        Ok(NativeAndAssets::issue(Self::TARGET, value))
    }

    fn resolve(
        _broker: &AccountId,
        credit: Credit<AccountId, NativeAndAssets>,
    ) -> Result<(), Credit<AccountId, NativeAndAssets>> {
        drop(credit);
        Ok(())
    }

    // The rate is constant, and the converter reads no state.
    #[cfg(feature = "runtime-benchmarks")]
    fn ensure_successful() {}
}

impl pallet_energy_broker::Config for Runtime {
    type ManageOrigin = EnsureRoot<AccountId>;
    type Balance = Balance;
    type HigherPrecisionBalance = sp_core::U256;
    type AssetKind = NativeOrAssetId;
    type Assets = NativeAndAssets;
    type AssetConverter = (
        NativeToEnergyConverter,
        LiquidEnergyToNativeConverter,
        StaticEnergyToNativeConverter,
        LiquidEnergyToEnergyConverter,
        StaticEnergyToEnergyConverter,
    );
    type FeelessAccounts = Equals<xcm_config::TreasuryAccount>;
    type SwapFeeTarget = ResolveAssetTo<pallet_treasury::TreasuryAccountId<Runtime>, Self::Assets>;
    type OnEnergySell = DynamicEnergy;
    type SwapFee = SwapFee;
    type EnergyAsset = VNRG;
    type BurnedEnergySessionsCount = BurnedEnergySessionsCount;
    type WeightInfo = pallet_energy_broker::weights::SubstrateWeight<Runtime>;
    #[cfg(feature = "runtime-benchmarks")]
    type BenchmarkHelper = EnergyBrokerBenchmarkHelper;
}

/// Picks what the `pallet_energy_broker` benchmarks swap and add as liquidity.
#[cfg(feature = "runtime-benchmarks")]
pub struct EnergyBrokerBenchmarkHelper;
#[cfg(feature = "runtime-benchmarks")]
impl pallet_energy_broker::BenchmarkHelper<NativeOrAssetId> for EnergyBrokerBenchmarkHelper {
    // The only path whose converter credits VNRG to the broker, so only its swap burns the
    // surplus and reports the sale to `DynamicEnergy`. Its converter also reads the payout quota.
    // Check the choice again when adding a converter.
    fn swap_path() -> (NativeOrAssetId, NativeOrAssetId) {
        (LiquidEnergyToNativeConverter::SOURCE, LiquidEnergyToNativeConverter::TARGET)
    }

    // The output of the energy sales, which drain it.
    fn liquidity_asset() -> NativeOrAssetId {
        NativeOrAssetId::Native
    }
}

parameter_types! {
    pub const ExpectedSessionDuration: u32 = EPOCH_DURATION_IN_BLOCKS * SECS_PER_BLOCK as u32;
    pub const AnnualPercentageRate: u32 = 100; // 10%
    pub MultiplierCoefficients: [FixedI128; 4] = [
        FixedI128::zero(), FixedI128::zero(), FixedI128::zero(), FixedI128::one(),
    ];
}

impl pallet_dynamic_energy::Config for Runtime {
    type ManageOrigin = EnsureRoot<AccountId>;
    type Balance = Balance;
    type HigherPrecisionBalance = sp_core::U256;
    type Staking = EnergyGeneration;
    type Warehouse = EnergyBroker;
    type UnixTime = Timestamp;
    type ExpectedSessionDuration = ExpectedSessionDuration;
    type DefaultAnnualPercentageRate = AnnualPercentageRate;
    type DefaultMultiplierCoefficients = MultiplierCoefficients;
}

parameter_types! {
    pub const GetConstantEnergyFee: Balance = 1_000_000_000;
}

impl pallet_energy_fee::Config for Runtime {
    type ManageOrigin = RootOrCouncilMoreThan<1, 2>;
    type GetConstantFee = GetConstantEnergyFee;
    type CustomFee = EnergyFee;
    type EnergyAsset = EnergyAsset;
    type StaticEnergyAsset = StaticEnergyAsset;
    type LiquidEnergyAsset = LiquidEnergyAsset;
    type EnergyExchange = energy::NativeToEnergyExchange;
    type OnWithdrawFee = NacManaging;
    type OnEnergyBurn = (EnergyBroker, DynamicEnergy);
    type FeeRecyclingRate = TreasuryExtension;
    type FeeRecyclingDestination =
        ResolveTo<pallet_treasury::TreasuryAccountId<Runtime>, Self::EnergyAsset>;
}

parameter_types! {
    pub const ProofLimit: u32 = 2048;
}

impl pallet_atomic_swap::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type SwapAction = pallet_atomic_swap::BalanceSwapAction<Self::AccountId, Balances>;
    type ProofLimit = ProofLimit;
}

parameter_types! {
    pub Prefix: &'static [u8] = b"Pay VTRS to the Vitreus:";
}

impl pallet_claiming::Config for Runtime {
    type Currency = Balances;
    type VestingSchedule = Vesting;
    type ClaimData = ();
    type OnClaim = NacManaging;
    type Prefix = Prefix;
    type WeightInfo = ();
}

#[derive(
    Decode, DecodeWithMemTracking, Encode, Clone, PartialEq, Eq, Debug, scale_info::TypeInfo,
)]
pub struct KickstartClaimData {
    collection_id: u32,
    item_id: u32,
    level: u32,
}

pub struct KickstartClaimHandler;
impl pallet_claiming::OnClaimHandler<AccountId, Balance, KickstartClaimData>
    for KickstartClaimHandler
{
    fn on_claim(
        who: &AccountId,
        _amount: Balance,
        data: Option<KickstartClaimData>,
    ) -> DispatchResult {
        use frame_support::traits::nonfungibles_v2::Mutate;
        use pallet_nfts::{ItemConfig, ItemSettings};

        const NFT_LEVEL_ATTRIBUTE_KEY: [u8; 3] = [0, 0, 1];

        if let Some(KickstartClaimData { collection_id, item_id, level }) = data {
            let item_config = ItemConfig { settings: ItemSettings::all_enabled() };

            <Nfts as Mutate<AccountId, ItemConfig>>::mint_into(
                &collection_id,
                &item_id,
                who,
                &item_config,
                true,
            )?;
            <Nfts as Mutate<AccountId, ItemConfig>>::set_attribute(
                &collection_id,
                &item_id,
                &Vec::from(NFT_LEVEL_ATTRIBUTE_KEY),
                &level.to_le_bytes(),
            )?;
        }

        Ok(())
    }
}

impl pallet_claiming::Config<pallet_claiming::Instance1> for Runtime {
    type Currency = Balances;
    type VestingSchedule = Vesting;
    type ClaimData = KickstartClaimData;
    type OnClaim = KickstartClaimHandler;
    type Prefix = Prefix;
    type WeightInfo = ();
}

parameter_types! {
    pub const MinVestedTransfer: Balance = 1;
    pub UnvestedFundsAllowedWithdrawReasons: WithdrawReasons =
        WithdrawReasons::except(WithdrawReasons::TRANSFER | WithdrawReasons::RESERVE);
}

impl pallet_vesting::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type Currency = Balances;
    type BlockNumberToBalance = ConvertInto;
    type MinVestedTransfer = MinVestedTransfer;
    type BlockNumberProvider = System;
    type WeightInfo = pallet_vesting::weights::SubstrateWeight<Runtime>;
    type UnvestedFundsAllowedWithdrawReasons = UnvestedFundsAllowedWithdrawReasons;
    const MAX_VESTING_SCHEDULES: u32 = 28;
}

impl pallet_simple_vesting::Config for Runtime {
    type Currency = Balances;
    type BlockNumberToBalance = ConvertInto;
    type Slash = Treasury;
}

// We implement CusomFee here since the RuntimeCall defined in construct_runtime! macro
impl CustomFee<RuntimeCall, DispatchInfoOf<RuntimeCall>, Balance, GetConstantEnergyFee>
    for EnergyFee
{
    fn dispatch_info_to_fee(
        runtime_call: &RuntimeCall,
        dispatch_info: Option<&DispatchInfoOf<RuntimeCall>>,
        calculated_fee: Option<Balance>,
    ) -> CallFee<Balance> {
        match runtime_call {
            RuntimeCall::Assets(..)
            | RuntimeCall::AssetRate(..)
            | RuntimeCall::Auctions(..)
            | RuntimeCall::Balances(..)
            | RuntimeCall::Bounties(..)
            | RuntimeCall::DynamicEnergy(..)
            | RuntimeCall::EnergyGeneration(..)
            | RuntimeCall::EnergyBroker(..)
            | RuntimeCall::Nfts(..)
            | RuntimeCall::AtomicSwap(..)
            | RuntimeCall::Claiming(..)
            | RuntimeCall::Kickstart(..)
            | RuntimeCall::Vesting(..)
            | RuntimeCall::NacManaging(..)
            | RuntimeCall::Privileges(..)
            | RuntimeCall::Council(..)
            | RuntimeCall::TechnicalCommittee(..)
            | RuntimeCall::TechnicalMembership(..)
            | RuntimeCall::Treasury(..)
            | RuntimeCall::TechnicalCommitteeTreasury(..)
            | RuntimeCall::Democracy(..)
            | RuntimeCall::Elections(..)
            | RuntimeCall::Session(..)
            | RuntimeCall::XcmPallet(..)
            | RuntimeCall::SimpleVesting(..)
            | RuntimeCall::Multisig(..)
            | RuntimeCall::Parameters(..)
            | RuntimeCall::Proxy(..)
            | RuntimeCall::Reputation(..)
            | RuntimeCall::OnDemandAssignmentProvider(..) => CallFee::Regular(Self::custom_fee()),

            // Experimental pallets, testnet only.
            #[cfg(feature = "testnet-runtime")]
            RuntimeCall::VitreusDex(..)
            | RuntimeCall::Launchpad(..)
            | RuntimeCall::LaunchTreasury(..) => CallFee::Regular(Self::custom_fee()),

            // Runs no EVM code, so it pays no EVM fee on top, see `CallFee::EVM`.
            RuntimeCall::EVM(pallet_evm::Call::withdraw { .. }) => {
                CallFee::Regular(Self::ethereum_fee())
            },
            RuntimeCall::EVM(..) | RuntimeCall::Ethereum(..) => CallFee::EVM(Self::ethereum_fee()),
            RuntimeCall::Utility(pallet_utility::Call::batch { calls })
            | RuntimeCall::Utility(pallet_utility::Call::batch_all { calls })
            | RuntimeCall::Utility(pallet_utility::Call::force_batch { calls }) => {
                fee_of_calls(calls)
            },
            // The fallback runs when the main call fails, so both are paid for.
            RuntimeCall::Utility(pallet_utility::Call::if_else { main, fallback }) => {
                fee_of_calls([main.as_ref(), fallback.as_ref()])
            },
            // The call inside runs from another origin, so the EVM fee of an EVM call inside is
            // charged to that origin's account, not to the signer.
            RuntimeCall::Utility(pallet_utility::Call::dispatch_as { call, .. })
            | RuntimeCall::Utility(pallet_utility::Call::dispatch_as_fallible { call, .. })
            | RuntimeCall::Utility(pallet_utility::Call::as_derivative { call, .. }) => {
                CallFee::Regular(
                    Self::dispatch_info_to_fee(call, None, calculated_fee).into_inner(),
                )
            },
            _ => CallFee::Regular(Self::weight_fee(runtime_call, dispatch_info, calculated_fee)),
        }
    }

    fn custom_fee() -> Balance {
        let next_multiplier = TransactionPayment::next_fee_multiplier();
        next_multiplier.saturating_mul_int(EnergyFee::base_fee())
    }

    fn weight_fee(
        runtime_call: &RuntimeCall,
        dispatch_info: Option<&DispatchInfoOf<RuntimeCall>>,
        calculated_fee: Option<Balance>,
    ) -> Balance {
        if let Some(fee) = calculated_fee {
            fee
        } else {
            let len = runtime_call.encode().len() as u32;
            if let Some(info) = dispatch_info {
                pallet_transaction_payment::Pallet::<Runtime>::compute_fee(len, info, Zero::zero())
            } else {
                let info = &runtime_call.get_dispatch_info();
                pallet_transaction_payment::Pallet::<Runtime>::compute_fee(len, info, Zero::zero())
            }
        }
    }
}

/// What calls dispatched together pay: what each would pay on its own, and at least the custom
/// fee.
fn fee_of_calls<'a>(calls: impl IntoIterator<Item = &'a RuntimeCall>) -> CallFee<Balance> {
    let fee = calls
        .into_iter()
        .map(|call| EnergyFee::dispatch_info_to_fee(call, None, None).into_inner())
        .fold(Balance::zero(), Balance::saturating_add)
        .max(EnergyFee::custom_fee());
    CallFee::Regular(fee)
}

parameter_types! {
    // One storage item; key size 20, value size 16.
    pub const ProxyDepositBase: Balance = deposit(1, 36);
    // Additional storage item size of 25 bytes: AccountId 20 + ProxyType 1 + delay 4.
    pub const ProxyDepositFactor: Balance = deposit(0, 25);
    pub const MaxProxies: u16 = 32;
    // One storage item; key size 20, value size 16.
    pub const AnnouncementDepositBase: Balance = deposit(1, 36);
    // Additional storage item size of 56 bytes: AccountId 20 + call hash 32 + block number 4.
    pub const AnnouncementDepositFactor: Balance = deposit(0, 56);
    pub const MaxPending: u16 = 32;
}

#[derive(
    Default,
    Copy,
    Clone,
    Eq,
    PartialEq,
    Ord,
    PartialOrd,
    Encode,
    Decode,
    DecodeWithMemTracking,
    RuntimeDebug,
    MaxEncodedLen,
    scale_info::TypeInfo,
)]
pub enum ProxyType {
    #[default]
    Any = 0,
    Staking = 1,
    // Experimental pallets, testnet only: a separate range from 64.
    #[cfg(feature = "testnet-runtime")]
    Launchpad = 64,
}

impl frame_support::traits::InstanceFilter<RuntimeCall> for ProxyType {
    fn filter(&self, c: &RuntimeCall) -> bool {
        match self {
            ProxyType::Any => true,
            ProxyType::Staking => {
                matches!(
                    c,
                    RuntimeCall::EnergyGeneration(..)
                        | RuntimeCall::Session(..)
                        | RuntimeCall::Utility(..)
                )
            },
            #[cfg(feature = "testnet-runtime")]
            ProxyType::Launchpad => {
                matches!(c, RuntimeCall::Launchpad(pallet_launchpad::Call::buy { .. }))
            },
        }
    }
    fn is_superset(&self, o: &Self) -> bool {
        match (self, o) {
            (x, y) if x == y => true,
            (ProxyType::Any, _) => true,
            (_, ProxyType::Any) => false,
            _ => false,
        }
    }
}

impl pallet_proxy::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type RuntimeCall = RuntimeCall;
    type Currency = Balances;
    type ProxyType = ProxyType;
    type ProxyDepositBase = ProxyDepositBase;
    type ProxyDepositFactor = ProxyDepositFactor;
    type MaxProxies = MaxProxies;
    type WeightInfo = pallet_proxy::weights::SubstrateWeight<Runtime>;
    type MaxPending = MaxPending;
    type CallHasher = BlakeTwo256;
    type AnnouncementDepositBase = AnnouncementDepositBase;
    type AnnouncementDepositFactor = AnnouncementDepositFactor;
    type BlockNumberProvider = System;
}

parameter_types! {
    // One storage item; key size is 20+32; value is size 4+4+16+20 bytes = 44 bytes.
    pub const DepositBase: Balance = deposit(1, 96);
    // Additional storage item size of 20 bytes.
    pub const DepositFactor: Balance = deposit(0, 20);
    pub const MaxSignatories: u32 = 100;
}

impl pallet_multisig::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type RuntimeCall = RuntimeCall;
    type Currency = Balances;
    type DepositBase = DepositBase;
    type DepositFactor = DepositFactor;
    type MaxSignatories = MaxSignatories;
    type WeightInfo = pallet_multisig::weights::SubstrateWeight<Runtime>;
    type BlockNumberProvider = System;
}

impl pallet_utility::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type RuntimeCall = RuntimeCall;
    type PalletsOrigin = OriginCaller;
    type WeightInfo = pallet_utility::weights::SubstrateWeight<Runtime>;
}

parameter_types! {
    pub const PreimageBaseDeposit: Balance = deposit(2, 64);
    pub const PreimageByteDeposit: Balance = deposit(0, 1);
    pub const PreimageHoldReason: RuntimeHoldReason = RuntimeHoldReason::Preimage(pallet_preimage::HoldReason::Preimage);
}

impl pallet_preimage::Config for Runtime {
    type WeightInfo = pallet_preimage::weights::SubstrateWeight<Runtime>;
    type RuntimeEvent = RuntimeEvent;
    type Currency = Balances;
    type ManagerOrigin = EnsureRoot<AccountId>;
    type Consideration = HoldConsideration<
        AccountId,
        Balances,
        PreimageHoldReason,
        LinearStoragePrice<PreimageBaseDeposit, PreimageByteDeposit, Balance>,
    >;
}

parameter_types! {
    pub MaximumSchedulerWeight: Weight = Perbill::from_percent(80) *
        BlockWeights::get().max_block;
    pub const MaxScheduledPerBlock: u32 = 50;
}

/// Used the compare the privilege of an origin inside the scheduler.
pub struct OriginPrivilegeCmp;

impl PrivilegeCmp<OriginCaller> for OriginPrivilegeCmp {
    fn cmp_privilege(left: &OriginCaller, right: &OriginCaller) -> Option<Ordering> {
        if left == right {
            return Some(Ordering::Equal);
        }

        match (left, right) {
            // Root is greater than anything.
            (OriginCaller::system(frame_system::RawOrigin::Root), _) => Some(Ordering::Greater),
            // Check which one has more yes votes.
            (
                OriginCaller::Council(pallet_collective::RawOrigin::Members(l_yes_votes, l_count)),
                OriginCaller::Council(pallet_collective::RawOrigin::Members(r_yes_votes, r_count)),
            ) => Some((l_yes_votes * r_count).cmp(&(r_yes_votes * l_count))),
            // For every other origin we don't care, as they are not used for `ScheduleOrigin`.
            _ => None,
        }
    }
}

impl pallet_scheduler::Config for Runtime {
    type RuntimeOrigin = RuntimeOrigin;
    type RuntimeEvent = RuntimeEvent;
    type PalletsOrigin = OriginCaller;
    type RuntimeCall = RuntimeCall;
    type MaximumWeight = MaximumSchedulerWeight;
    type ScheduleOrigin = RootOrCouncilAtLeast<1, 2>;
    type MaxScheduledPerBlock = MaxScheduledPerBlock;
    type WeightInfo = pallet_scheduler::weights::SubstrateWeight<Runtime>;
    type OriginPrivilegeCmp = OriginPrivilegeCmp;
    type Preimages = Preimage;
    type BlockNumberProvider = System;
}

impl pallet_sudo::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type RuntimeCall = RuntimeCall;
    type WeightInfo = pallet_sudo::weights::SubstrateWeight<Runtime>;
}

impl parachains_origin::Config for Runtime {}

impl parachains_configuration::Config for Runtime {
    type WeightInfo = weights::runtime_parachains_configuration::WeightInfo<Runtime>;
}

impl parachains_shared::Config for Runtime {
    type DisabledValidators = Session;
}

impl parachains_session_info::Config for Runtime {
    type ValidatorSet = Historical;
}

/// Special `RewardValidators` that does nothing ;)
pub struct RewardValidators;
impl parachains_inclusion::RewardValidators for RewardValidators {
    fn reward_backing(_: impl IntoIterator<Item = ValidatorIndex>) {}
    fn reward_bitfields(_: impl IntoIterator<Item = ValidatorIndex>) {}
}

impl parachains_inclusion::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type DisputesHandler = ParasDisputes;
    type RewardValidators = RewardValidators;
    type MessageQueue = MessageQueue;
    type WeightInfo = weights::runtime_parachains_inclusion::WeightInfo<Runtime>;
}

parameter_types! {
    pub const ParasUnsignedPriority: TransactionPriority = TransactionPriority::MAX;
}

impl parachains_paras::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type UnsignedPriority = ParasUnsignedPriority;
    type NextSessionRotation = Babe;
    type QueueFootprinter = ParaInclusion;
    type OnNewHead = Registrar;
    type WeightInfo = weights::runtime_parachains_paras::WeightInfo<Runtime>;
    type AssignCoretime = CoretimeAssignmentProvider;
    type Fungible = EnergyAsset;
    // `remove_upgrade_cooldown` burns this much VNRG from its caller for each block of cooldown
    // left, so 1000 gVolt for a day. The burn bypasses `OnEnergyBurn`: neither dynamic energy nor
    // the energy broker counts it.
    type CooldownRemovalMultiplier = ConstUint<{ 1000 * 1_000_000_000 / DAYS as u128 }>;
    type AuthorizeCurrentCodeOrigin = EnsureRoot<AccountId>;
}

parameter_types! {
    /// Amount of weight that can be spent per block to service messages.
    ///
    /// # WARNING
    ///
    /// This is not a good value for para-chains since the `Scheduler` already uses up to 80% block weight.
    pub MessageQueueServiceWeight: Weight = Perbill::from_percent(20) * BlockWeights::get().max_block;
    pub MessageQueueIdleServiceWeight: Weight = Perbill::from_percent(20) * BlockWeights::get().max_block;
    pub const MessageQueueHeapSize: u32 = 65_536;
    pub const MessageQueueMaxStale: u32 = 8;
}

/// Message processor to handle any messages that were enqueued into the `MessageQueue` pallet.
pub struct MessageProcessor;
impl ProcessMessage for MessageProcessor {
    type Origin = AggregateMessageOrigin;

    fn process_message(
        message: &[u8],
        origin: Self::Origin,
        meter: &mut WeightMeter,
        id: &mut [u8; 32],
    ) -> Result<bool, ProcessMessageError> {
        use xcm::latest::Junction;

        let para = match origin {
            AggregateMessageOrigin::Ump(UmpQueueId::Para(para)) => para,
        };
        xcm_builder::ProcessXcmMessage::<
            Junction,
            xcm_executor::XcmExecutor<xcm_config::XcmConfig>,
            RuntimeCall,
        >::process_message(message, Junction::Parachain(para.into()), meter, id)
    }
}

impl pallet_message_queue::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type Size = u32;
    type HeapSize = MessageQueueHeapSize;
    type MaxStale = MessageQueueMaxStale;
    type ServiceWeight = MessageQueueServiceWeight;
    type IdleMaxServiceWeight = MessageQueueIdleServiceWeight;
    #[cfg(not(feature = "runtime-benchmarks"))]
    type MessageProcessor = MessageProcessor;
    #[cfg(feature = "runtime-benchmarks")]
    type MessageProcessor =
        pallet_message_queue::mock_helpers::NoopMessageProcessor<AggregateMessageOrigin>;
    type QueueChangeHandler = ParaInclusion;
    type QueuePausedQuery = ();
    type WeightInfo = pallet_message_queue::weights::SubstrateWeight<Runtime>;
}

impl parachains_dmp::Config for Runtime {}

parameter_types! {
    pub const HrmpChannelSizeAndCapacityWithSystemRatio: Percent = Percent::from_percent(100);
}

impl parachains_hrmp::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type RuntimeOrigin = RuntimeOrigin;
    type ChannelManager = EnsureRoot<AccountId>;
    type Currency = Balances;
    // Use the `HrmpChannelSizeAndCapacityWithSystemRatio` ratio from the actual active
    // `HostConfiguration` configuration for `hrmp_channel_max_message_size` and
    // `hrmp_channel_max_capacity`.
    type DefaultChannelSizeAndCapacityWithSystem = ActiveConfigHrmpChannelSizeAndCapacityRatio<
        Runtime,
        HrmpChannelSizeAndCapacityWithSystemRatio,
    >;
    type VersionWrapper = XcmPallet;
    type WeightInfo = weights::runtime_parachains_hrmp::WeightInfo<Self>;
}

impl parachains_paras_inherent::Config for Runtime {
    type WeightInfo = weights::runtime_parachains_paras_inherent::WeightInfo<Runtime>;
}

impl parachains_scheduler::Config for Runtime {
    type AssignmentProvider = CoretimeAssignmentProvider;
}

parameter_types! {
    pub const OnDemandTrafficDefaultValue: FixedU128 = FixedU128::from_u32(1);
    // Blocks of on-demand revenue kept for `request_revenue_at`: two timeslices of 80 blocks.
    pub const MaxHistoricalRevenue: u32 = 2 * 80;
    pub const OnDemandPalletId: PalletId = PalletId(*b"py/ondmd");
}

impl parachains_assigner_on_demand::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type Currency = Balances;
    type TrafficDefaultValue = OnDemandTrafficDefaultValue;
    type WeightInfo = weights::runtime_parachains_assigner_on_demand::WeightInfo<Runtime>;
    type MaxHistoricalRevenue = MaxHistoricalRevenue;
    type PalletId = OnDemandPalletId;
}

impl parachains_assigner_coretime::Config for Runtime {}

parameter_types! {
    // Parachain that `Coretime` accepts broker calls from, besides Root. It is in the system
    // range, which only Root can register, and stays unregistered while Root assigns the cores.
    pub const BrokerId: u32 = 1005;
    pub const BrokerPalletId: PalletId = PalletId(*b"py/broke");
    pub MaxXcmTransactWeight: Weight = Weight::from_parts(200_000_000, 20_000);
}

/// Account of the broker pallet on the coretime chain.
pub struct BrokerPot;
impl Get<InteriorLocation> for BrokerPot {
    fn get() -> InteriorLocation {
        Junction::AccountId32 { network: None, id: BrokerPalletId::get().into_account_truncating() }
            .into()
    }
}

impl coretime::Config for Runtime {
    type RuntimeOrigin = RuntimeOrigin;
    type RuntimeEvent = RuntimeEvent;
    type BrokerId = BrokerId;
    type BrokerPotLocation = BrokerPot;
    type WeightInfo = weights::runtime_parachains_coretime::WeightInfo<Runtime>;
    // There is no coretime chain, so nothing is sent to the broker.
    type SendXcm = ();
    type AssetTransactor = xcm_config::LocalAssetTransactor;
    type AccountToLocation =
        xcm_config::AliasesIntoAccountKey20<xcm_config::ThisNetwork, AccountId>;
    type MaxXcmTransactWeight = MaxXcmTransactWeight;
}

impl parachains_initializer::Config for Runtime {
    type Randomness = pallet_babe::RandomnessFromOneEpochAgo<Runtime>;
    type ForceOrigin = EnsureRoot<AccountId>;
    type CoretimeOnNewSession = ();
    type WeightInfo = weights::runtime_parachains_initializer::WeightInfo<Runtime>;
}

impl parachains_disputes::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type RewardValidators = ();
    type SlashingHandler = parachains_slashing::SlashValidatorsForDisputes<ParasSlashing>;
    type WeightInfo = weights::runtime_parachains_disputes::WeightInfo<Runtime>;
}

impl parachains_slashing::Config for Runtime {
    type KeyOwnerProofSystem = Historical;
    type KeyOwnerProof =
        <Self::KeyOwnerProofSystem as KeyOwnerProofSystem<(KeyTypeId, ValidatorId)>>::Proof;
    type KeyOwnerIdentification = <Self::KeyOwnerProofSystem as KeyOwnerProofSystem<(
        KeyTypeId,
        ValidatorId,
    )>>::IdentificationTuple;
    type HandleReports = parachains_slashing::SlashingReportHandler<
        Self::KeyOwnerIdentification,
        Offences,
        ReportLongevity,
    >;
    type WeightInfo = weights::runtime_parachains_disputes_slashing::WeightInfo<Runtime>;
    type BenchmarkingConfig = parachains_slashing::BenchConfig<1000>;
}

parameter_types! {
    pub const ParaDeposit: Balance = prod_or_fast!(20_000 * UNITS, 1_000 * UNITS);
    pub const ParaDataByteDeposit: Balance = 2;
}

impl paras_registrar::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type RuntimeOrigin = RuntimeOrigin;
    type Currency = Balances;
    type OnSwap = Slots;
    type ParaDeposit = ParaDeposit;
    type DataDepositPerByte = ParaDataByteDeposit;
    type WeightInfo = weights::runtime_common_paras_registrar::WeightInfo<Runtime>;
}

parameter_types! {
    pub LeasePeriod: BlockNumber = prod_or_fast!(4 * WEEKS, 1 * WEEKS, "VITREUS_LEASE_PERIOD");
}

impl slots::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type Currency = Balances;
    type Registrar = Registrar;
    type LeasePeriod = LeasePeriod;
    type LeaseOffset = ();
    type ForceOrigin = EnsureRoot<Self::AccountId>;
    type WeightInfo = weights::runtime_common_slots::WeightInfo<Runtime>;
}

impl paras_sudo_wrapper::Config for Runtime {}

parameter_types! {
    // The average auction is 7 days long, so this will be 70% for ending period.
    // 5 Days = 72000 Blocks @ 6 sec per block
    pub const EndingPeriod: BlockNumber = prod_or_fast!(5 * DAYS, 2 * HOURS);
    // ~ 1000 samples per day -> ~ 20 blocks per sample -> 2 minute samples
    pub const SampleLength: BlockNumber = 2 * MINUTES;
}

impl auctions::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type Leaser = Slots;
    type Registrar = Registrar;
    type EndingPeriod = EndingPeriod;
    type SampleLength = SampleLength;
    type Randomness = pallet_babe::RandomnessFromOneEpochAgo<Runtime>;
    type InitiateOrigin = RootOrCouncilMoreThan<1, 2>;
    type WeightInfo = weights::runtime_common_auctions::WeightInfo<Runtime>;
}

parameter_types! {
    pub const FaucetMaxAmount: Balance = 1000 * UNITS;
    pub const FaucetAccumulationPeriod: BlockNumber = 1 * DAYS;
}

#[cfg(feature = "testnet-runtime")]
impl pallet_faucet::Config for Runtime {
    type MaxAmount = FaucetMaxAmount;
    type AccumulationPeriod = FaucetAccumulationPeriod;
    type WeightInfo = pallet_faucet::weights::SubstrateWeight<Runtime>;
}

// Create the runtime by composing the FRAME pallets that were previously configured.
construct_runtime!(
    pub enum Runtime {
        System: frame_system = 0,
        Timestamp: pallet_timestamp = 1,
        Babe: pallet_babe = 2,
        Grandpa: pallet_grandpa = 3,
        Balances: pallet_balances = 4,
        Assets: pallet_assets = 5,
        AssetRate: pallet_asset_rate = 6,
        TransactionPayment: pallet_transaction_payment = 7,
        Sudo: pallet_sudo = 8,
        PoolAssets: pallet_assets::<Instance1> = 9,
        AssetsFreezer: pallet_assets_freezer = 10,
        Parameters: pallet_parameters = 12,

        EVM: pallet_evm = 15,
        EVMChainId: pallet_evm_chain_id = 16,
        Ethereum: pallet_ethereum = 17,
        // HotfixSufficients (removed) = 18,
        Nfts: pallet_nfts = 19,
        Reputation: pallet_reputation = 20,
        AtomicSwap: pallet_atomic_swap = 21,
        Claiming: pallet_claiming = 22,
        Vesting: pallet_vesting = 23,
        SimpleVesting: pallet_simple_vesting = 24,
        Kickstart: pallet_claiming::<Instance1> = 27,

        // Authorship must be before session in order to note author in the correct session and era
        // for im-online and staking.
        Authorship: pallet_authorship = 30,
        ImOnline: pallet_im_online = 31,
        NacManaging: pallet_nac_managing = 32,
        EnergyFee: pallet_energy_fee = 33,
        Offences: pallet_offences = 34,
        Session: pallet_session = 35,
        Utility: pallet_utility = 36,
        Historical: pallet_session::historical = 37,
        AuthorityDiscovery: pallet_authority_discovery = 38,
        EnergyGeneration: pallet_energy_generation = 39,
        EnergyBroker: pallet_energy_broker = 40,
        Privileges: pallet_privileges = 41,
        DynamicEnergy: pallet_dynamic_energy = 42,
        Proxy: pallet_proxy = 44,

        // Governance-related pallets
        Scheduler: pallet_scheduler = 45,
        Preimage: pallet_preimage = 46,
        Council: pallet_collective::<Instance1> = 47,
        TechnicalCommittee: pallet_collective::<Instance2> = 48,
        TechnicalMembership: pallet_membership::<Instance1> = 49,
        Treasury: pallet_treasury = 50,
        TreasuryExtension: pallet_treasury_extension = 51,
        Bounties: pallet_bounties = 52,
        Democracy: pallet_democracy = 53,
        Elections: pallet_elections_phragmen = 54,
        Multisig: pallet_multisig = 55,
        DemocracyExtension: pallet_democracy_extension = 56,
        TechnicalCommitteeTreasury: pallet_treasury::<Instance1> = 58,

        // Parachains pallets
        ParachainsOrigin: parachains_origin::{Pallet, Origin} = 60,
        Configuration: parachains_configuration::{Pallet, Call, Storage, Config<T>} = 61,
        ParasShared: parachains_shared::{Pallet, Call, Storage} = 62,
        ParaInclusion: parachains_inclusion::{Pallet, Call, Storage, Event<T>} = 63,
        ParaInherent: parachains_paras_inherent::{Pallet, Call, Storage, Inherent} = 64,
        ParaScheduler: parachains_scheduler::{Pallet, Storage} = 65,
        Paras: parachains_paras::{Pallet, Call, Storage, Event<T>, Config<T>, ValidateUnsigned} = 66,
        Initializer: parachains_initializer::{Pallet, Call, Storage} = 67,
        Dmp: parachains_dmp::{Pallet, Storage} = 68,
        Hrmp: parachains_hrmp::{Pallet, Call, Storage, Event<T>, Config<T>} = 70,
        ParaSessionInfo: parachains_session_info::{Pallet, Storage} = 71,
        ParasDisputes: parachains_disputes::{Pallet, Call, Storage, Event<T>} = 72,
        ParasSlashing: parachains_slashing::{Pallet, Call, Storage, ValidateUnsigned} = 73,
        // ParaAssignmentProvider (removed) = 74,
        CoretimeAssignmentProvider: parachains_assigner_coretime = 75,
        OnDemandAssignmentProvider: parachains_assigner_on_demand = 76,

        // Parachain Onboarding Pallets. Start indices at 80 to leave room.
        Registrar: paras_registrar::{Pallet, Call, Storage, Event<T>} = 80,
        Slots: slots::{Pallet, Call, Storage, Event<T>} = 81,
        ParasSudoWrapper: paras_sudo_wrapper::{Pallet, Call} = 82,
        Auctions: auctions = 83,
        Coretime: coretime = 85,

        // Pallet for sending XCM.
        XcmPallet: pallet_xcm::{Pallet, Call, Storage, Event<T>, Origin, Config<T>} = 99,

        // Generalized message queue
        MessageQueue: pallet_message_queue::{Pallet, Call, Storage, Event<T>} = 100,

        // BEEFY Bridges support.
        Beefy: pallet_beefy::{Pallet, Call, Storage, Config<T>, ValidateUnsigned} = 200,
        // MMR leaf construction must be after session in order to have a leaf's next_auth_set
        // refer to block<N>. See https://github.com/polkadot-fellows/runtimes/issues/160 for details.
        Mmr: pallet_mmr = 201,
        MmrLeaf: pallet_beefy_mmr = 202,

        // DEX and launchpad. The base pallet and the LP tokens come without their calls, so pools
        // and LP tokens change only through `VitreusDex`.
        #[cfg(feature = "testnet-runtime")]
        DexPoolAssets: pallet_assets::<Instance2> exclude_parts { Call } = 207,
        #[cfg(feature = "testnet-runtime")]
        DexPoolAssetsFreezer: pallet_assets_freezer::<Instance2> = 208,
        #[cfg(feature = "testnet-runtime")]
        DexAssetConversion: pallet_asset_conversion exclude_parts { Call } = 209,
        #[cfg(feature = "testnet-runtime")]
        VitreusDex: pallet_vitreus_dex = 210,
        #[cfg(feature = "testnet-runtime")]
        Launchpad: pallet_launchpad = 211,
        #[cfg(feature = "testnet-runtime")]
        LaunchTreasury: pallet_launch_treasury = 212,

        #[cfg(feature = "testnet-runtime")]
        Faucet: pallet_faucet = 240,

        // ManualBridge (removed) = 245,
    }
);

/// The address format for describing accounts.
pub type Address = AccountId;
/// Block header type as expected by this runtime.
pub type Header = generic::Header<BlockNumber, BlakeTwo256>;
/// Block type as expected by this runtime.
pub type Block = generic::Block<Header, UncheckedExtrinsic>;
/// A Block signed with a Justification
pub type SignedBlock = generic::SignedBlock<Block>;
/// BlockId type as expected by this runtime.
pub type BlockId = generic::BlockId<Block>;
/// The extensions to the basic transaction logic.
// `CheckEnergyFee` is still a `SignedExtension`, which the wrapper adapts.
#[allow(deprecated)]
pub type TxExtension = (
    frame_system::CheckNonZeroSender<Runtime>,
    frame_system::CheckSpecVersion<Runtime>,
    frame_system::CheckTxVersion<Runtime>,
    frame_system::CheckGenesis<Runtime>,
    frame_system::CheckEra<Runtime>,
    frame_system::CheckNonce<Runtime>,
    frame_system::CheckWeight<Runtime>,
    pallet_transaction_payment::ChargeTransactionPayment<Runtime>,
    sp_runtime::traits::transaction_extension::AsTransactionExtension<
        pallet_energy_fee::CheckEnergyFee<Runtime>,
    >,
);
/// Unchecked extrinsic type as expected by this runtime.
pub type UncheckedExtrinsic =
    fp_self_contained::UncheckedExtrinsic<Address, RuntimeCall, Signature, TxExtension>;
/// Extrinsic type that has already been checked.
pub type CheckedExtrinsic =
    fp_self_contained::CheckedExtrinsic<AccountId, RuntimeCall, TxExtension, H160>;
/// The payload being signed in transactions.
pub type SignedPayload = generic::SignedPayload<RuntimeCall, TxExtension>;

/// All migrations that will run on the next runtime upgrade.
///
/// A release's migrations stay here until every network has run them. THE ORDER IS IMPORTANT.
#[rustfmt::skip]
pub type Migrations = (
    migrations::V0217,
    migrations::Unreleased,
    migrations::Permanent,
);

/// Executive: handles dispatch to the various modules.
pub type Executive = frame_executive::Executive<
    Runtime,
    Block,
    frame_system::ChainContext<Runtime>,
    Runtime,
    AllPalletsWithSystem,
    Migrations,
>;

#[cfg(feature = "runtime-benchmarks")]
#[macro_use]
extern crate frame_benchmarking;

#[cfg(feature = "runtime-benchmarks")]
impl frame_system_benchmarking::Config for Runtime {}

#[cfg(all(feature = "runtime-benchmarks", feature = "mainnet-runtime"))]
mod benches {
    define_benchmarks!(
        [frame_system, SystemBench::<Runtime>]
        [pallet_evm, EVM]
        [pallet_parameters, Parameters]
        [pallet_treasury_extension, TreasuryExtension]
        [pallet_energy_broker, EnergyBroker]
        [polkadot_runtime_parachains::assigner_on_demand, OnDemandAssignmentProvider]
        // `request_revenue_at` fails while `SendXcm` is `()`: benchmark the other calls only.
        [polkadot_runtime_parachains::coretime, Coretime]
    );
}

#[cfg(all(feature = "runtime-benchmarks", feature = "testnet-runtime"))]
mod benches {
    define_benchmarks!(
        [frame_system, SystemBench::<Runtime>]
        [pallet_evm, EVM]
        [pallet_parameters, Parameters]
        [pallet_treasury_extension, TreasuryExtension]
        [pallet_energy_broker, EnergyBroker]
        [polkadot_runtime_parachains::assigner_on_demand, OnDemandAssignmentProvider]
        // `request_revenue_at` fails while `SendXcm` is `()`: benchmark the other calls only.
        [polkadot_runtime_parachains::coretime, Coretime]
        [pallet_vitreus_dex, VitreusDex]
        [pallet_launchpad, Launchpad]
        [pallet_launch_treasury, LaunchTreasury]
    );
}
