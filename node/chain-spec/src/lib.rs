#![allow(dead_code, unused_imports, clippy::type_complexity, clippy::identity_op)]

use sc_chain_spec::{
    ChainSpecExtension, ChainType, Properties, DEV_RUNTIME_PRESET, LOCAL_TESTNET_RUNTIME_PRESET,
};
use serde::{Deserialize, Serialize};

use vitreus_power_plant_runtime::{
    genesis_config_presets::DEVNET_RUNTIME_PRESET, SS58Prefix, WASM_BINARY,
};

/// Node `ChainSpec` extensions.
///
/// Additional parameters for some Substrate core modules,
/// customizable from the chain spec.
#[derive(Default, Clone, Serialize, Deserialize, ChainSpecExtension)]
#[serde(rename_all = "camelCase")]
pub struct Extensions {
    /// Block numbers with known hashes.
    pub fork_blocks: sc_client_api::ForkBlocks<polkadot_primitives::Block>,
    /// Known bad block hashes.
    pub bad_blocks: sc_client_api::BadBlocks<polkadot_primitives::Block>,
    /// The light sync state.
    ///
    /// This value will be set by the `sync-state rpc` implementation.
    pub light_sync_state: sc_sync_state_rpc::LightSyncStateExtension,
}

/// Specialized `ChainSpec`. This is a specialization of the general Substrate ChainSpec type.
pub type ChainSpec = sc_service::GenericChainSpec<Extensions>;

#[cfg(feature = "testnet-native")]
pub fn development_config() -> ChainSpec {
    let wasm_binary = WASM_BINARY.expect("WASM not available");

    ChainSpec::builder(wasm_binary, Default::default())
        .with_name("Development")
        .with_id("dev")
        .with_chain_type(ChainType::Development)
        .with_properties(properties())
        .with_genesis_config_preset_name(DEV_RUNTIME_PRESET)
        .build()
}

#[cfg(feature = "testnet-native")]
pub fn devnet_config() -> ChainSpec {
    let wasm_binary = WASM_BINARY.expect("WASM not available");

    ChainSpec::builder(wasm_binary, Default::default())
        .with_name("Devnet")
        .with_id("devnet")
        .with_chain_type(ChainType::Custom("Devnet".to_string()))
        .with_properties(properties())
        .with_genesis_config_preset_name(DEVNET_RUNTIME_PRESET)
        .build()
}

#[cfg(feature = "testnet-native")]
pub fn localnet_config() -> ChainSpec {
    let wasm_binary = WASM_BINARY.expect("WASM not available");

    ChainSpec::builder(wasm_binary, Default::default())
        .with_name("Localnet")
        .with_id("localnet")
        .with_chain_type(ChainType::Local)
        .with_properties(properties())
        .with_genesis_config_preset_name(LOCAL_TESTNET_RUNTIME_PRESET)
        .build()
}

pub fn testnet_config() -> Result<ChainSpec, String> {
    ChainSpec::from_json_bytes(
        &include_bytes!("../chain-specs/vitreus-power-plant-testnet.json")[..],
    )
}

pub fn stagenet_config() -> Result<ChainSpec, String> {
    ChainSpec::from_json_bytes(
        &include_bytes!("../chain-specs/vitreus-power-plant-stagenet.json")[..],
    )
}

pub fn mainnet_config() -> Result<ChainSpec, String> {
    ChainSpec::from_json_bytes(
        &include_bytes!("../chain-specs/vitreus-power-plant-mainnet.json")[..],
    )
}

fn properties() -> Properties {
    let mut properties = Properties::new();
    properties.insert("isEthereum".into(), true.into());
    properties.insert("ss58Format".into(), SS58Prefix::get().into());
    properties.insert("tokenSymbol".into(), "VTRS".into());
    properties.insert("tokenDecimals".into(), 18.into());
    properties
}
