use frame_support::traits::ConstU64;
use pallet_evm_precompile_balances_erc20::{Erc20BalancesPrecompile, Erc20Metadata};
use pallet_evm_precompile_modexp::Modexp;
use pallet_evm_precompile_simple::{ECRecover, ECRecoverPublicKey, Identity, Ripemd160, Sha256};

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
pub type VitreusPrecompiles<R> = PrecompileSetBuilder<
    R,
    (
        // Skip precompiles if out of range.
        PrecompilesInRangeInclusive<(AddressU64<1>, AddressU64<4095>), VitreusPrecompilesAt<R>>,
    ),
>;
