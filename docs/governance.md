# Governance

What the council, the technical committee and VTRS holders can do on Vitreus.

This page describes mainnet. On testnet the periods are shorter, and only Root can propose a public referendum.

A referendum that passes runs its call as Root, and the `sudo` key gives the same rights. Root can do everything in the tables below except the veto, with no spending limit.

## How a motion works

A member of the council or the committee proposes a call with `council.propose` or `technicalCommittee.propose`, and the other members vote on it. Once the votes for the motion reach its `threshold`, any account can close it with `council.close` or `technicalCommittee.close`, and this runs the call. A motion can also be closed after its voting period ends. Then the members who haven't voted count as votes for it if the prime member voted for it, and as votes against it otherwise.

The Members column in the tables below shows what share of all members has to vote for a motion. Set the motion's `threshold` to at least that many votes. If it is lower, the motion can pass without enough votes for its call, and the call fails.

An approved treasury spend is not paid automatically. Any account can call `payout` of the same treasury to send the funds to the recipient. By default, the approval expires after 30 days.

## Council

| What they can do | Members | Calls |
| --- | --- | --- |
| Spend up to 500,000 VTRS from the treasury in one motion | ≥ 3/5 | `treasury.spend` |
| Cancel a treasury spend | > 1/2 | `treasury.voidSpend` |
| Approve a bounty of up to 500,000 VTRS and propose its curator | ≥ 3/5 | `bounties.approveBounty`, `bounties.proposeCurator`, `bounties.approveBountyWithCurator` |
| Close a bounty or remove its curator | > 1/2 | `bounties.closeBounty`, `bounties.unassignCurator` |
| Propose a referendum that needs a super-majority to pass at a low turnout | ≥ 1/2 | `democracy.externalPropose` |
| Propose a referendum that a simple majority of votes decides | ≥ 3/5 | `democracy.externalProposeMajority` |
| Propose a referendum that needs a super-majority to be rejected at a low turnout | All | `democracy.externalProposeDefault` |
| Cancel an ongoing referendum, once for the same proposal | ≥ 2/3 | `democracy.emergencyCancel` |
| Change the members of the technical committee and its prime member | > 1/2 | all calls of `technicalMembership` except `changeKey` |
| Remove an identity record or a username | ≥ 3/5 | `identity.killIdentity`, `identity.killUsername` |
| Cancel a slash that is not applied yet | ≥ 3/4 | `energyGeneration.cancelDeferredSlash` |
| Set the minimum commission of validators and the reputation points for authoring a block | ≥ 3/4 | `energyGeneration.setMinCommission`, `energyGeneration.setBlockAuthoringReward` |
| Set the base fee, the fee multiplier of full blocks and the limit on the energy that fees burn in a block | > 1/2 | all calls of `energyFee` |
| Set asset rates, such as the rate at which SNRG is exchanged for VTRS | > 1/2 | all calls of `assetRate` |
| Schedule a call, which later runs with the approval of the same motion | ≥ 1/2 | all calls of `scheduler` |

The council can also send XCM messages to parachains with `xcmPallet.send`. Any number of votes is enough to send one. The message carries the result of the vote, such as 5 of 7, and each parachain decides how many votes it requires.

## Technical committee

| What they can do | Members | Calls |
| --- | --- | --- |
| Spend up to 1,000,000 VTRS, or VNRG worth as much, from the committee's treasury in one motion | ≥ 2/3 | `technicalCommitteeTreasury.spend` |
| Cancel a spend from the committee's treasury | > 1/2 | `technicalCommitteeTreasury.voidSpend` |
| Veto a referendum that the council proposed, before its voting starts. This also blocks `externalPropose` of the same proposal for 7 days | Any one | `democracy.vetoExternal` inside `technicalCommittee.execute` |
| Start the vote on a council proposal right away, with a voting period of at least 3 hours. The proposal has to come from `externalProposeMajority` or `externalProposeDefault` | ≥ 2/3 | `democracy.fastTrack` |
| Start the vote on such a council proposal with a voting period shorter than 3 hours | All | `democracy.fastTrack` |
| Cancel a public proposal. Its deposits go to the treasury | All | `democracy.cancelProposal` |
| Set the electorate, the amount of VTRS that the turnout of referenda is measured against | ≥ 2/3 | `democracyExtension.setElectorate` |

## VTRS holders

| What they can do | Calls |
| --- | --- |
| Vote in a referendum or delegate the votes | `democracy.vote`, `democracy.delegate` |
| Propose a referendum | `democracy.propose` |
| Support a public proposal, so that it goes to a vote sooner | `democracy.second` |
| Vote for council members or run for the council | `elections.vote`, `elections.submitCandidacy` |
