use crate::Runtime;
use frame_support::traits::{ConstU64, GetDefault};
use pallet_evm_precompile_balances_erc20::{Erc20BalancesPrecompile, Erc20Metadata};
use pallet_evm_precompile_modexp::Modexp;
use pallet_evm_precompile_simple::{ECRecover, ECRecoverPublicKey, Identity, Ripemd160, Sha256};
use pallet_evm_precompileset_assets_erc20::Erc20AssetsPrecompileSet;
use sp_core::H160;

use precompile_utils::precompile_set::*;

pub struct NativeErc20Metadata;

/// ERC20 metadata for the native token.
impl Erc20Metadata for NativeErc20Metadata {
    /// Returns the name of the token.
    fn name() -> &'static str {
        "VTRS token"
    }

    /// Returns the symbol of the token.
    fn symbol() -> &'static str {
        "VTRS"
    }

    /// Returns the decimals places of the token.
    fn decimals() -> u8 {
        18
    }

    /// Must return `true` only if it represents the main native currency of
    /// the network. It must be the currency used in `pallet_evm`.
    fn is_native_currency() -> bool {
        // In the EVM environment native currency is VNRG
        false
    }
}

type EthereumPrecompilesChecks = (AcceptDelegateCall, CallableByContract, CallableByPrecompile);

// Contracts call precompiles by address, so once a runtime on a network has used an address, no
// other precompile may take it. A removed precompile stays here as `RemovedPrecompileAt` with its
// name in a comment, and only that precompile may come back to its address.
//
// Each precompile here from 1024 on has `REVERT_CODE` at its address, and a removed one keeps it.
// A new one gets it from a `WriteRevertCodeAt` migration.
#[precompile_utils::precompile_name_from_address]
type VitreusPrecompilesAt<R> = (
    // Ethereum precompiles:
    // We allow DELEGATECALL to stay compliant with Ethereum behavior.
    PrecompileAt<AddressU64<1>, ECRecover, EthereumPrecompilesChecks>,
    PrecompileAt<AddressU64<2>, Sha256, EthereumPrecompilesChecks>,
    PrecompileAt<AddressU64<3>, Ripemd160, EthereumPrecompilesChecks>,
    PrecompileAt<AddressU64<4>, Identity, EthereumPrecompilesChecks>,
    PrecompileAt<AddressU64<5>, Modexp, EthereumPrecompilesChecks>,
    // Non-Vitreus specific nor Ethereum precompiles :
    RemovedPrecompileAt<AddressU64<1024>>, // Sha3FIPS256
    PrecompileAt<AddressU64<1025>, ECRecoverPublicKey, (CallableByContract, CallableByPrecompile)>,
    // Vitreus specific precompiles:
    PrecompileAt<
        AddressU64<2048>,
        // Zero while the runtime doesn't meter storage growth (`GasLimitStorageGrowthRatio` is 0).
        // A transfer can create an account, so the value must change once the runtime meters it.
        Erc20BalancesPrecompile<R, NativeErc20Metadata, ConstU64<0>>,
        (CallableByContract, CallableByPrecompile),
    >,
);

/// The PrecompileSet installed in the Vitreus runtime.
/// The following distribution has been decided for the precompiles
/// 0-1023: Ethereum Mainnet Precompiles
/// 1024-2047 Precompiles that are not in Ethereum Mainnet but are neither Vitreus specific
/// 2048-4095 Vitreus specific precompiles
/// An asset's ERC-20 precompile sits at [`assets::asset_precompile_address`].
pub type VitreusPrecompiles<R> = PrecompileSetBuilder<
    R,
    (
        // Skip precompiles if out of range.
        PrecompilesInRangeInclusive<(AddressU64<1>, AddressU64<4095>), VitreusPrecompilesAt<R>>,
        // An asset's address starts with its id, so `PrecompileSetStartingWith` gets an empty
        // prefix and the set checks the whole address in `account_to_asset_id`.
        PrecompileSetStartingWith<
            GetDefault,
            Erc20AssetsPrecompileSet<R>,
            (CallableByContract, CallableByPrecompile),
        >,
    ),
>;

/// `PUSH1 0 PUSH1 0 REVERT`, the code pallet-revive also reports at its precompiles' addresses.
pub const REVERT_CODE: [u8; 5] = hex_literal::hex!("60006000fd");

/// The addresses of the fixed precompiles in [`VitreusPrecompiles`] from 1024 on, which hold
/// [`REVERT_CODE`].
pub fn non_ethereum_fixed_precompiles() -> impl Iterator<Item = H160> {
    VitreusPrecompiles::<Runtime>::used_addresses_h160()
        .filter(|address| *address >= H160::from_low_u64_be(1024))
}

pub mod assets {
    use super::REVERT_CODE;
    use crate::{AccountId, AssetId, Runtime, EVM, VNRG};
    use alloc::vec::Vec;
    use frame_support::traits::Defensive;
    use pallet_assets::AssetsCallback;
    use pallet_evm::AccountCodes;
    use pallet_evm_precompileset_assets_erc20::AccountIdAssetIdConversion;
    use sp_core::H160;

    /// The bytes after the asset id in [`asset_precompile_address`].
    const ASSET_PRECOMPILE_SUFFIX: [u8; 16] =
        hex_literal::hex!("000000000000000000000000 0120 0000");

    /// An asset's ERC-20 precompile address, or `None` for VNRG and for an id beyond `u32`.
    ///
    /// The address follows pallet-revive's layout of a precompile set, with the asset id in the
    /// first 4 bytes and the set's prefix 0x0120 in bytes 16 and 17. Asset Hub uses the same
    /// prefix for its trust-backed assets.
    ///
    /// VNRG has none because it is the EVM's native currency, and an ERC-20 for it would be a
    /// second way to spend the balance that pays for gas.
    pub fn asset_precompile_address(asset_id: AssetId) -> Option<H160> {
        if asset_id == VNRG::get() {
            return None;
        }

        let mut address = [0u8; 20];
        address[..4].copy_from_slice(&u32::try_from(asset_id).ok()?.to_be_bytes());
        address[4..].copy_from_slice(&ASSET_PRECOMPILE_SUFFIX);
        Some(H160(address))
    }

    impl AccountIdAssetIdConversion<AccountId, AssetId> for Runtime {
        fn account_to_asset_id(account: AccountId) -> Option<(Vec<u8>, AssetId)> {
            let [a, b, c, d, suffix @ ..] = account.0;
            let asset_id = u32::from_be_bytes([a, b, c, d]).into();

            if suffix == ASSET_PRECOMPILE_SUFFIX && asset_id != VNRG::get() {
                Some((suffix.to_vec(), asset_id))
            } else {
                None
            }
        }

        fn asset_id_to_account(_prefix: &[u8], asset_id: AssetId) -> AccountId {
            asset_precompile_address(asset_id)
                .map(AccountId::from)
                .defensive_unwrap_or_default()
        }
    }

    /// Writes code that reverts at an asset's ERC-20 precompile address when the asset is created
    /// and removes it when the asset is destroyed.
    ///
    /// Contracts and tools that check an address for code before calling it see the precompile
    /// only with code there. A call with less gas than one storage read skips the precompile and
    /// runs this code, so it reverts instead of succeeding with an empty answer. Creating an asset
    /// whose address already holds code fails with `CallbackFailed`.
    pub struct EvmRevertCode;
    impl AssetsCallback<AssetId, AccountId> for EvmRevertCode {
        fn created(id: &AssetId, _owner: &AccountId) -> Result<(), ()> {
            if let Some(address) = asset_precompile_address(*id) {
                frame_support::ensure!(!AccountCodes::<Runtime>::contains_key(address), ());
                EVM::create_account(address, REVERT_CODE.to_vec(), None).map_err(|_| ())?;
            }

            Ok(())
        }

        fn destroyed(id: &AssetId) -> Result<(), ()> {
            // `remove_account` drops the sufficient reference that `create_account` took, so it
            // runs only where code was written. Assets created at genesis skip `created` and may
            // have no code.
            if let Some(address) = asset_precompile_address(*id) {
                if AccountCodes::<Runtime>::contains_key(address) {
                    EVM::remove_account(&address);
                }
            }

            Ok(())
        }
    }
}

pub mod migrations {
    use super::REVERT_CODE;
    use crate::{Runtime, EVM};
    use core::marker::PhantomData;
    use frame_support::{
        traits::{Defensive, Get, OnRuntimeUpgrade},
        weights::Weight,
    };
    use pallet_evm::AccountCodes;
    use sp_core::H160;

    /// Writes [`REVERT_CODE`] at `address` if it holds no code, and returns the weight.
    ///
    /// Other code stays in place and is logged as an error.
    pub fn write_revert_code(address: H160) -> Weight {
        let db = <Runtime as frame_system::Config>::DbWeight::get();
        let code = AccountCodes::<Runtime>::get(address);
        if !code.is_empty() {
            if code != REVERT_CODE {
                log::error!("{address:?} holds code other than the revert code");
            }
            return db.reads(1);
        }

        let _ = EVM::create_account(address, REVERT_CODE.to_vec(), None)
            .defensive_proof("Writing code with no caller can't fail");
        log::info!("Wrote the revert code at {address:?}");
        // Reading the code takes 1 read, and `create_account` 2 reads and 3 writes. If it creates
        // the account, `NacManaging` mints a NAC NFT for it with 8 reads and 8 writes more when the
        // first item id it tries is free.
        db.reads_writes(1 + 2 + 8, 3 + 8)
    }

    /// Writes [`REVERT_CODE`] at the address of a precompile that has run without it, as
    /// [`EvmRevertCode`] does at a new asset's ERC-20 precompile.
    ///
    /// [`EvmRevertCode`]: super::assets::EvmRevertCode
    pub struct WriteRevertCodeAt<PrecompileAddress>(PhantomData<PrecompileAddress>);
    impl<PrecompileAddress: Get<H160>> OnRuntimeUpgrade for WriteRevertCodeAt<PrecompileAddress> {
        fn on_runtime_upgrade() -> Weight {
            write_revert_code(PrecompileAddress::get())
        }

        #[cfg(feature = "try-runtime")]
        fn post_upgrade(_state: alloc::vec::Vec<u8>) -> Result<(), sp_runtime::TryRuntimeError> {
            frame_support::ensure!(
                AccountCodes::<Runtime>::get(PrecompileAddress::get()) == REVERT_CODE,
                "A precompile address holds no revert code"
            );
            Ok(())
        }
    }
}
