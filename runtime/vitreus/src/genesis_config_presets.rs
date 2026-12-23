//! Genesis presets of the chains that the node builds from code. Mainnet, stagenet and testnet
//! load their raw chain specs instead.
//!
//! Both networks' runtimes have them, because benchmarks build their genesis from
//! [`DEV_RUNTIME_PRESET`] by default.

use crate::{
    areas::TreasuryPalletId, opaque::SessionKeys, vtrs, AccountId, AssetsConfig, BabeConfig,
    Balance, BalancesConfig, ConfigurationConfig, CouncilConfig, DynamicEnergyConfig,
    EVMChainIdConfig, EnergyBrokerConfig, EnergyGenerationConfig, ImOnlineId, NacManagingConfig,
    PrivilegesConfig, ReputationConfig, ReputationPoint, RuntimeGenesisConfig, SessionConfig,
    StakerStatus, SudoConfig, TechnicalCommitteeConfig, BABE_GENESIS_EPOCH_CONFIG,
    COLLABORATIVE_VALIDATOR_REPUTATION_THRESHOLD, LNRG, SNRG, VNRG,
};
#[cfg(not(feature = "std"))]
use alloc::format;
use alloc::{vec, vec::Vec};
use frame_support::build_struct_json_patch;
use hex_literal::hex;
use pallet_grandpa::AuthorityId as GrandpaId;
use polkadot_primitives::{AssignmentId, ValidatorId};
use sp_authority_discovery::AuthorityId as AuthorityDiscoveryId;
use sp_consensus_babe::AuthorityId as BabeId;
use sp_consensus_beefy::ecdsa_crypto::AuthorityId as BeefyId;
use sp_core::{crypto::get_public_from_string_or_panic, ecdsa};
use sp_genesis_builder::{PresetId, DEV_RUNTIME_PRESET, LOCAL_TESTNET_RUNTIME_PRESET};
use sp_runtime::{traits::AccountIdConversion, Perbill};

pub const DEVNET_RUNTIME_PRESET: &str = "devnet";

const INITIAL_ENERGY_BALANCE: Balance = 100_000_000_000_000_000_000u128;

/// Min validator stake for user who has NAC level = 1.
const MIN_COMMON_VALIDATOR_BOND: Balance = 1_000_000 * vtrs::UNITS;

/// Min validator stake for user who has NAC level > 1.
const MIN_TRUST_VALIDATOR_BOND: Balance = 1 * vtrs::UNITS;

const MIN_COOPERATOR_BOND: Balance = 1_000_000_000_000_000_000;
const ENERGY_PER_STAKE_CURRENCY: Balance = 19_909_091_036_891;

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
    validators: Vec<(AccountId, AccountId, SessionKeys)>,
    chain_id: u64,
) -> serde_json::Value {
    let root_key = alith();
    let mut endowed_accounts =
        vec![alith(), baltathar(), charleth(), dorothy(), ethan(), faith(), goliath(), treasury()];
    for (stash, controller, _) in &validators {
        for account in [stash, controller] {
            if !endowed_accounts.contains(account) {
                endowed_accounts.push(*account);
            }
        }
    }

    const ENDOWMENT: Balance = 1_000_000 * vtrs::UNITS;
    const STASH: Balance = ENDOWMENT / 1_000_000;
    let stakers = validators
        .iter()
        .map(|(stash, controller, _)| (*stash, *controller, STASH, StakerStatus::Validator))
        .collect::<Vec<_>>();

    build_struct_json_patch!(RuntimeGenesisConfig {
        sudo: SudoConfig { key: Some(root_key) },
        balances: BalancesConfig {
            balances: endowed_accounts
                .iter()
                .map(|account| (*account, ENDOWMENT))
                .collect::<Vec<_>>(),
        },
        babe: BabeConfig { epoch_config: BABE_GENESIS_EPOCH_CONFIG },
        council: CouncilConfig {
            members: endowed_accounts.iter().cloned().take(3).collect::<Vec<_>>()
        },
        evm_chain_id: EVMChainIdConfig { chain_id },
        energy_broker: EnergyBrokerConfig { energy_capacity: Some(1_000_000_000_000) },
        assets: AssetsConfig {
            assets: vec![
                (VNRG::get(), root_key, false, 1),
                (SNRG::get(), root_key, false, 1),
                (LNRG::get(), root_key, false, 1),
            ],
            metadata: vec![
                (VNRG::get(), "Energy".as_bytes().to_vec(), "VNRG".as_bytes().to_vec(), 18),
                (SNRG::get(), "Static Energy".as_bytes().to_vec(), "SNRG".as_bytes().to_vec(), 18),
                (LNRG::get(), "Liquid Energy".as_bytes().to_vec(), "LNRG".as_bytes().to_vec(), 18),
            ],
            accounts: endowed_accounts
                .iter()
                .map(|account| (VNRG::get(), *account, INITIAL_ENERGY_BALANCE))
                .collect::<Vec<_>>(),
        },
        reputation: ReputationConfig {
            accounts: stakers
                .iter()
                .flat_map(|x| {
                    [
                        (x.0, COLLABORATIVE_VALIDATOR_REPUTATION_THRESHOLD.into()),
                        (x.1, COLLABORATIVE_VALIDATOR_REPUTATION_THRESHOLD.into()),
                    ]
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
                .map(|(stash, controller, keys)| (*controller, *stash, keys.clone()))
                .collect::<Vec<_>>(),
        },
        technical_committee: TechnicalCommitteeConfig {
            members: endowed_accounts.iter().cloned().skip(3).take(3).collect::<Vec<_>>(),
        },
        dynamic_energy: DynamicEnergyConfig {
            energy_burn: 10_000_000_000,
            energy_sale: 10_000_000_000,
            total_stake: stakers.iter().map(|x| x.2).sum(),
        },
        energy_generation: EnergyGenerationConfig {
            validator_count: 125,
            minimum_validator_count: validators.len() as u32,
            invulnerables: validators.iter().map(|x| x.0).collect::<Vec<_>>(),
            slash_reward_fraction: Perbill::from_percent(10),
            min_cooperator_bond: MIN_COOPERATOR_BOND,
            min_common_validator_bond: MIN_COMMON_VALIDATOR_BOND,
            min_trust_validator_bond: MIN_TRUST_VALIDATOR_BOND,
            stakers,
            energy_per_stake_currency: ENERGY_PER_STAKE_CURRENCY,
            block_authoring_reward: ReputationPoint(24),
        },
        configuration: ConfigurationConfig { config: default_parachains_host_configuration() },
    })
}

/// The stash, controller and session keys of a validator, all derived from `seed`.
fn authority_keys_from_seed(seed: &str) -> (AccountId, AccountId, SessionKeys) {
    (
        get_public_from_string_or_panic::<ecdsa::Public>(&format!("{seed}//stash")).into(),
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
