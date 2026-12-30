//! Genesis presets of the chains that the node builds from code. Mainnet, stagenet and testnet
//! load their raw chain specs instead.
//!
//! Both networks' runtimes have them, because benchmarks build their genesis from
//! [`DEV_RUNTIME_PRESET`] by default.

use crate::{
    evm::{asset_precompile_address, non_ethereum_fixed_precompiles, REVERT_CODE},
    opaque::SessionKeys,
    treasury::TreasuryPalletId,
    vnrg, vtrs, AccountId, AssetsConfig, BabeConfig, Balance, BalancesConfig, ConfigurationConfig,
    CouncilConfig, DynamicEnergyConfig, EVMChainIdConfig, EVMConfig, EnergyBroker,
    EnergyBrokerConfig, EnergyGenerationConfig, ImOnlineId, NacManagingConfig, PrivilegesConfig,
    ReputationConfig, ReputationPoint, RuntimeGenesisConfig, SessionConfig, StakerStatus,
    SudoConfig, TechnicalCommitteeConfig, BABE_GENESIS_EPOCH_CONFIG,
    COLLABORATIVE_VALIDATOR_REPUTATION_THRESHOLD, LNRG, SNRG, VNRG,
};
use alloc::{collections::BTreeMap, vec, vec::Vec};
use fp_evm::GenesisAccount;
use frame_support::build_struct_json_patch;
use hex_literal::hex;
use pallet_grandpa::AuthorityId as GrandpaId;
use pallet_reputation::ReputationRecord;
use polkadot_primitives::{AssignmentId, ValidatorId};
use sp_authority_discovery::AuthorityId as AuthorityDiscoveryId;
use sp_consensus_babe::AuthorityId as BabeId;
use sp_consensus_beefy::ecdsa_crypto::AuthorityId as BeefyId;
use sp_core::{crypto::get_public_from_string_or_panic, ecdsa, H160, U256};
use sp_genesis_builder::{PresetId, DEV_RUNTIME_PRESET, LOCAL_TESTNET_RUNTIME_PRESET};
use sp_runtime::{traits::AccountIdConversion, Perbill};

pub const DEVNET_RUNTIME_PRESET: &str = "devnet";

pub fn preset_names() -> Vec<PresetId> {
    vec![
        PresetId::from(DEV_RUNTIME_PRESET),
        PresetId::from(LOCAL_TESTNET_RUNTIME_PRESET),
        PresetId::from(DEVNET_RUNTIME_PRESET),
    ]
}

pub fn get_preset(id: &PresetId) -> Option<Vec<u8>> {
    let patch = match id.as_ref() {
        DEV_RUNTIME_PRESET => development_genesis(),
        LOCAL_TESTNET_RUNTIME_PRESET => local_testnet_genesis(),
        DEVNET_RUNTIME_PRESET => devnet_genesis(),
        _ => return None,
    };
    Some(
        serde_json::to_string(&patch)
            .expect("serialization to json is expected to work. qed.")
            .into_bytes(),
    )
}

pub fn alith() -> AccountId {
    AccountId::from(hex!("f24FF3a9CF04c71Dbc94D0b566f7A27B94566cac"))
}

pub fn baltathar() -> AccountId {
    AccountId::from(hex!("3Cd0A705a2DC65e5b1E1205896BaA2be8A07c6e0"))
}

pub fn charleth() -> AccountId {
    AccountId::from(hex!("798d4Ba9baf0064Ec19eB4F0a1a45785ae9D6DFc"))
}

pub fn dorothy() -> AccountId {
    AccountId::from(hex!("773539d4Ac0e786233D90A233654ccEE26a613D9"))
}

pub fn ethan() -> AccountId {
    AccountId::from(hex!("Ff64d3F6efE2317EE2807d223a0Bdc4c0c49dfDB"))
}

pub fn faith() -> AccountId {
    AccountId::from(hex!("C0F0f4ab324C46e55D02D0033343B4Be8A55532d"))
}

pub fn goliath() -> AccountId {
    AccountId::from(hex!("7BF369283338E12C90514468aa3868A551AB2929"))
}

fn treasury() -> AccountId {
    TreasuryPalletId::get().into_account_truncating()
}

fn development_genesis() -> serde_json::Value {
    dev_chain_genesis(vec![authority_keys_from_seed("Alice")], 19434)
}

fn local_testnet_genesis() -> serde_json::Value {
    dev_chain_genesis(
        vec![authority_keys_from_seed("Alice"), authority_keys_from_seed("Bob")],
        19434,
    )
}

fn devnet_genesis() -> serde_json::Value {
    dev_chain_genesis(
        vec![authority_keys_from_seed("Alice"), authority_keys_from_seed("Bob")],
        19433,
    )
}

fn dev_chain_genesis(
    validators: Vec<(AccountId, SessionKeys)>,
    chain_id: u64,
) -> serde_json::Value {
    let root_key = alith();
    let mut endowed_accounts =
        vec![alith(), baltathar(), charleth(), dorothy(), ethan(), faith(), goliath(), treasury()];
    for (stash, _) in &validators {
        if !endowed_accounts.contains(stash) {
            endowed_accounts.push(*stash);
        }
    }

    const ENDOWMENT: Balance = 1_000_000 * vtrs::UNITS;
    const STASH: Balance = ENDOWMENT / 1_000_000;
    const BROKER_ENERGY_CAPACITY: Balance = vnrg::UNITS / 1_000;

    let broker = EnergyBroker::account_id();
    let stakers = validators
        .iter()
        .map(|(stash, _)| (*stash, *stash, STASH, StakerStatus::Validator))
        .collect::<Vec<_>>();

    let genesis_assets = vec![
        (VNRG::get(), root_key, false, 1),
        (SNRG::get(), root_key, false, 1),
        (LNRG::get(), root_key, false, 1),
    ];
    // Live networks have the revert code at the non-Ethereum fixed precompiles. Assets created at
    // genesis skip `EvmRevertCode`, so their ERC-20 precompiles get the code here too.
    let asset_precompiles =
        genesis_assets.iter().filter_map(|(id, ..)| asset_precompile_address(*id));
    let evm_accounts =
        evm_genesis_accounts(asset_precompiles.chain(non_ethereum_fixed_precompiles()));

    build_struct_json_patch!(RuntimeGenesisConfig {
        sudo: SudoConfig { key: Some(root_key) },
        balances: BalancesConfig {
            balances: endowed_accounts
                .iter()
                .chain([&broker])
                .map(|account| (*account, ENDOWMENT))
                .collect::<Vec<_>>(),
        },
        babe: BabeConfig { epoch_config: BABE_GENESIS_EPOCH_CONFIG },
        council: CouncilConfig {
            members: endowed_accounts.iter().cloned().take(3).collect::<Vec<_>>()
        },
        evm_chain_id: EVMChainIdConfig { chain_id },
        evm: EVMConfig { accounts: evm_accounts },
        energy_broker: EnergyBrokerConfig { energy_capacity: Some(BROKER_ENERGY_CAPACITY) },
        assets: AssetsConfig {
            assets: genesis_assets,
            metadata: vec![
                (VNRG::get(), "Energy".as_bytes().to_vec(), "VNRG".as_bytes().to_vec(), 18),
                (SNRG::get(), "Static Energy".as_bytes().to_vec(), "SNRG".as_bytes().to_vec(), 18),
                (LNRG::get(), "Liquid Energy".as_bytes().to_vec(), "LNRG".as_bytes().to_vec(), 18),
            ],
            accounts: endowed_accounts
                .iter()
                .map(|account| (VNRG::get(), *account, 100 * vnrg::UNITS))
                .chain([(VNRG::get(), broker, BROKER_ENERGY_CAPACITY)])
                .collect::<Vec<_>>(),
        },
        reputation: ReputationConfig {
            accounts: validators
                .iter()
                .map(|(stash, _)| {
                    let record = ReputationRecord {
                        reputation: COLLABORATIVE_VALIDATOR_REPUTATION_THRESHOLD.into(),
                        updated: 0,
                    };
                    (*stash, record)
                })
                .collect::<Vec<_>>(),
        },
        nac_managing: NacManagingConfig {
            accounts: endowed_accounts.iter().map(|account| (*account, 2)).collect::<Vec<_>>(),
            owners: vec![treasury()],
        },
        privileges: PrivilegesConfig { date: Some((2024, 5, 15)) },
        session: SessionConfig {
            keys: validators
                .iter()
                .map(|(stash, keys)| (*stash, *stash, keys.clone()))
                .collect::<Vec<_>>(),
        },
        technical_committee: TechnicalCommitteeConfig {
            members: endowed_accounts.iter().cloned().skip(3).take(3).collect::<Vec<_>>(),
        },
        dynamic_energy: DynamicEnergyConfig {
            energy_burn: 10_000_000_000,
            // These values set the exchange rate to 2 gVolt per VTRS on the testnet runtime.
            energy_sale: 200_000_000,
            total_stake: 52_596 * vtrs::UNITS,
        },
        energy_generation: EnergyGenerationConfig {
            validator_count: 125,
            minimum_validator_count: validators.len() as u32,
            invulnerables: validators.iter().map(|x| x.0).collect::<Vec<_>>(),
            slash_reward_fraction: Perbill::from_percent(10),
            min_cooperator_bond: vtrs::UNITS,
            min_common_validator_bond: 1_000_000 * vtrs::UNITS,
            min_trust_validator_bond: vtrs::UNITS,
            stakers,
            energy_per_stake_currency: 19_909_091_036_891,
            block_authoring_reward: ReputationPoint(24),
        },
        configuration: ConfigurationConfig { config: default_parachains_host_configuration() },
    })
}

/// The stash and session keys of a validator, all derived from `seed`.
fn authority_keys_from_seed(seed: &str) -> (AccountId, SessionKeys) {
    (
        get_public_from_string_or_panic::<ecdsa::Public>(seed).into(),
        SessionKeys {
            grandpa: get_public_from_string_or_panic::<GrandpaId>(seed),
            babe: get_public_from_string_or_panic::<BabeId>(seed),
            im_online: get_public_from_string_or_panic::<ImOnlineId>(seed),
            para_validator: get_public_from_string_or_panic::<ValidatorId>(seed),
            para_assignment: get_public_from_string_or_panic::<AssignmentId>(seed),
            authority_discovery: get_public_from_string_or_panic::<AuthorityDiscoveryId>(seed),
            beefy: get_public_from_string_or_panic::<BeefyId>(seed),
        },
    )
}

/// Pallet-evm's genesis writes the revert code at `addresses` through `create_account`, as
/// `EvmRevertCode` does, so the callback removes it when an asset created at genesis is destroyed.
fn evm_genesis_accounts(
    addresses: impl IntoIterator<Item = H160>,
) -> BTreeMap<H160, GenesisAccount> {
    addresses
        .into_iter()
        .map(|address| {
            let account = GenesisAccount {
                nonce: U256::zero(),
                balance: U256::zero(),
                storage: Default::default(),
                code: REVERT_CODE.to_vec(),
            };
            (address, account)
        })
        .collect()
}

fn default_parachains_host_configuration(
) -> polkadot_runtime_parachains::configuration::HostConfiguration<polkadot_primitives::BlockNumber>
{
    use polkadot_primitives::{node_features::FeatureIndex, NodeFeatures, SchedulerParams};

    polkadot_runtime_parachains::configuration::HostConfiguration {
        validation_upgrade_cooldown: 2,
        code_retention_period: 1200,
        // Not `MAX_POV_SIZE`: dev chains keep the PoV limit of the live networks.
        max_pov_size: 5 * 1024 * 1024,
        max_head_data_size: 32 * 1024,
        max_upward_queue_count: 8,
        max_upward_queue_size: 1024 * 1024,
        max_downward_message_size: 50 * 1024,
        max_upward_message_size: 50 * 1024,
        max_upward_message_num_per_candidate: 5,
        hrmp_channel_max_capacity: 8,
        hrmp_channel_max_total_size: 8 * 1024,
        hrmp_max_parachain_inbound_channels: 4,
        hrmp_channel_max_message_size: 1024 * 1024,
        hrmp_max_parachain_outbound_channels: 4,
        hrmp_max_message_num_per_candidate: 5,
        dispute_post_conclusion_acceptance_period: 600,
        no_show_slots: 2,
        n_delay_tranches: 25,
        needed_approvals: 2,
        relay_vrf_modulo_samples: 2,
        minimum_validation_upgrade_delay: 5,
        node_features: NodeFeatures::from_element(
            (1u8 << (FeatureIndex::EnableAssignmentsV2 as usize))
                | (1u8 << (FeatureIndex::ElasticScalingMVP as usize)),
        ),
        scheduler_params: SchedulerParams {
            group_rotation_frequency: 20,
            paras_availability_period: 4,
            lookahead: 3,
            // No core serves the on-demand pool, so orders would be paid for and never served.
            on_demand_queue_max_size: 0,
            ..Default::default()
        },
        ..Default::default()
    }
}

#[test]
fn default_parachains_host_configuration_is_consistent() {
    default_parachains_host_configuration().panic_if_not_consistent();
}
