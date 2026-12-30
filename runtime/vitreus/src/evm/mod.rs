mod currency;
mod impls;
mod precompiles;

pub use impls::{estimated_transaction_weight, TransactionConverter};
pub use precompiles::assets::{asset_precompile_address, EvmRevertCode};
pub use precompiles::{migrations, non_ethereum_fixed_precompiles, REVERT_CODE};

use currency::CurrencyAdapter;
use impls::{FindAuthorTruncated, FixedFeeCalculator};
use precompiles::VitreusPrecompiles;

use crate::{
    Babe, EVMChainId, EnergyAsset, EnergyFee, Runtime, Timestamp, NORMAL_DISPATCH_RATIO,
    WEIGHT_MILLISECS_PER_BLOCK,
};
use fp_evm::weight_per_gas;
use frame_support::{
    parameter_types,
    traits::{ConstU32, ConstU64},
    weights::Weight,
};
use pallet_ethereum::PostLogContent;
use pallet_evm::{EnsureAccountId20, IdentityAddressMapping};
use sp_core::U256;
use sp_runtime::Permill;

#[cfg(feature = "mainnet-runtime")]
use {
    frame_support::traits::Get, pallet_evm::EnsureAllowedCreateAddress, sp_core::H160,
    sp_std::vec::Vec,
};

parameter_types! {
    pub DefaultElasticity: Permill = Permill::from_parts(1_000_000);
}

impl pallet_evm_chain_id::Config for Runtime {}

const BLOCK_GAS_LIMIT: u64 = 75_000_000;
const MAX_POV_SIZE: u64 = 5 * 1024 * 1024;

parameter_types! {
    pub BlockGasLimit: U256 = U256::from(BLOCK_GAS_LIMIT);
    pub const GasLimitPovSizeRatio: u64 = BLOCK_GAS_LIMIT.saturating_div(MAX_POV_SIZE);
    pub PrecompilesValue: VitreusPrecompiles<Runtime> = VitreusPrecompiles::<_>::new();
    pub WeightPerGas: Weight =
        Weight::from_parts(weight_per_gas(
                BLOCK_GAS_LIMIT, NORMAL_DISPATCH_RATIO, WEIGHT_MILLISECS_PER_BLOCK
                ),
            0,
        );
}

#[cfg(feature = "mainnet-runtime")]
parameter_types! {
    pub ContractDeployers: Vec<H160> = crate::dynamic_params::evm::ContractDeployers::get().into();
}

impl pallet_evm::Config for Runtime {
    type AccountProvider = pallet_evm::FrameSystemAccountProvider<Self>;
    type FeeCalculator = FixedFeeCalculator;
    type GasWeightMapping = pallet_evm::FixedGasWeightMapping<Self>;
    type WeightPerGas = WeightPerGas;
    type BlockHashMapping = pallet_ethereum::EthereumBlockHashMapping<Self>;
    type CallOrigin = EnsureAccountId20;
    #[cfg(feature = "mainnet-runtime")]
    type CreateOriginFilter = EnsureAllowedCreateAddress<ContractDeployers>;
    #[cfg(feature = "testnet-runtime")]
    type CreateOriginFilter = ();
    // Checks the signer of the transaction, not the contract that creates another one.
    type CreateInnerOriginFilter = Self::CreateOriginFilter;
    type WithdrawOrigin = EnsureAccountId20;
    type AddressMapping = IdentityAddressMapping;
    type Currency = CurrencyAdapter<EnergyAsset>;
    type PrecompilesType = VitreusPrecompiles<Self>;
    type PrecompilesValue = PrecompilesValue;
    type ChainId = EVMChainId;
    type BlockGasLimit = BlockGasLimit;
    type Runner = pallet_evm::runner::stack::Runner<Self>;
    type OnChargeTransaction = EnergyFee;
    type OnCreate = ();
    type FindAuthor = FindAuthorTruncated<Babe>;
    type GasLimitPovSizeRatio = GasLimitPovSizeRatio;
    // 0 turns off metering of storage growth: the gas of a transaction doesn't cover the storage
    // it adds.
    type GasLimitStorageGrowthRatio = ConstU64<0>;
    type Timestamp = Timestamp;
    type WeightInfo = pallet_evm::weights::SubstrateWeight<Runtime>;

    // Cancun, not Frontier's default Osaka, whose calldata floor price (EIP-7623) changes gas
    // estimates. Cancun's EIP-6780 lets SELFDESTRUCT remove only contracts created in the same
    // transaction, and the runner clears a removed contract's storage in full, so the clearing
    // stays within that transaction's gas.
    fn config() -> &'static pallet_evm::EvmConfig {
        static CONFIG: pallet_evm::EvmConfig = pallet_evm::EvmConfig::cancun();
        &CONFIG
    }
}

parameter_types! {
    pub const PostBlockAndTxnHashes: PostLogContent = PostLogContent::BlockAndTxnHashes;
}

impl pallet_ethereum::Config for Runtime {
    type StateRoot = pallet_ethereum::IntermediateStateRoot<Self::Version>;
    type PostLogContent = PostBlockAndTxnHashes;
    type ExtraDataLength = ConstU32<30>;
}
