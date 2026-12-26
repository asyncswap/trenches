// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 AsyncSwap Labs, Inc.
//! On-chain contract interfaces for Robinhood Chain (Uniswap v4 stack) via
//! alloy's `sol!` macro — real ABI encoding, no hand-rolled calldata.

use alloy::primitives::{address, Address};
use alloy::sol;

// The addresses that differ per chain.
//
// These were `const`, which is another way of saying "this app runs on exactly
// one chain". The config has always accepted several networks, so pointing it
// at a second EVM chain produced a bot that looked configured and swapped
// against contracts that are not there.
//
// One table per chain, chosen by chain id. Resolved per call rather than cached:
// `C` changes chain without restarting, and a value latched at startup would
// quietly outlive the chain it belongs to.
//
// PERMIT2 is NOT here. It is deployed deterministically, at the same address on
// every chain, so it stays a constant — the one thing about this that genuinely
// does not vary.
pub struct Venues {
    pub pool_manager: Address,
    pub position_manager: Address,
    pub state_view: Address,
    pub universal_router: Address,
    /// Uniswap v3 factory and router, and the wrapped-native token that is the
    /// ETH side of every v3 pool.
    pub v3_factory: Address,
    pub swap_router_02: Address,
    pub weth: Address,
    /// Flaunch: the hook-and-factory, its wrapped ETH, and the conversion hook.
    /// ZERO where Flaunch is not deployed.
    pub flaunch_pm: Address,
    pub fleth: Address,
    pub fleth_hooks: Address,
    /// pons, Robinhood Chain's launchpad. ZERO elsewhere — discovery skips a
    /// launchpad whose address is zero rather than scanning for an event that
    /// cannot be emitted.
    pub pons_factory: Address,
    pub pons_v2_factory: Address,
    pub pons_v2_hook: Address,
    /// pools.trade, Uniswap's own launchpad: the LiquidityLauncher every
    /// launch goes through. An instant launch initializes an ordinary,
    /// hookless v4 pool against native ETH in the same transaction; a crowd
    /// launch runs an auction first and the pool appears at graduation.
    pub pools_launcher: Address,
    /// pools.fun, the launchpad that deploys straight into a SushiSwap V3 pool.
    /// The launched token is always token0 and the pool is always 1% fee /
    /// 200 spacing. ZERO where it is not deployed.
    pub pools_fun: Address,
    /// Sushi's OWN launchpad, a different contract with a different
    /// `TokenLaunched` — both are live and both feed Sushi V3 pools, so
    /// discovery watches each by address rather than by event signature.
    pub sushi_launchpad: Address,
    /// Sushi's V3 factory. A v3 router is bound to its factory, so a pool
    /// registered here CANNOT be traded through Uniswap's SwapRouter02 — this
    /// is what separates a Sushi pool from a Uniswap one.
    pub sushi_v3_factory: Address,
    /// Sushi's swap path: RedSnwapper is the entry point (and the approval
    /// target for sells); it executes a route against the RouteProcessor.
    pub sushi_red_snwapper: Address,
    pub sushi_route_processor: Address,
    /// The second quote asset pools.fun launches against. Most launches pair
    /// WETH, but a real minority pair USDG, and pricing one as the other is
    /// off by orders of magnitude.
    pub usdg: Address,
    /// Flap (flap.sh): a launchpad whose Portal is factory, bonding curve and
    /// router in one contract. Every launch trades against the Portal while it
    /// is on its curve, and the Portal keeps routing it after graduation, so
    /// one address is the whole venue. ZERO where Flap is not deployed.
    pub flap_portal: Address,
    /// PancakeSwap V3 — the DEX a non-tax Flap launch graduates into on BNB
    /// Chain. Read-only here: the pool's `slot0` and Swap logs are what the
    /// tape and price use once a launch has left its curve. Trades still go
    /// through the Portal, which routes to the pool itself. ZERO elsewhere.
    pub pancake_v3_factory: Address,
    /// PancakeSwap's SmartRouter: a fork of Uniswap's swap-router-contracts,
    /// so it takes SwapRouter02's exact-input params (no deadline) and the
    /// same multicall + unwrapWETH9 sell shape. Verified live: its `factory()`
    /// is the V3 factory above and its `WETH9()` is WBNB. The approval target
    /// for a PancakeSwap sell.
    pub pancake_router: Address,
}

/// Official Robinhood Chain deployment.
static ROBINHOOD: Venues = Venues {
    pool_manager: address!("8366a39CC670B4001A1121B8F6A443A643e40951"),
    position_manager: address!("58daec3116aae6D93017bAAea7749052E8a04fA7"),
    state_view: address!("f3334192d15450cdd385c8b70e03f9a6bd9e673b"),
    universal_router: address!("8876789976dEcBfCbBbe364623C63652db8C0904"),
    v3_factory: address!("1f7d7550b1b028f7571e69a784071f0205fd2efa"),
    swap_router_02: address!("caf681a66d020601342297493863e78c959e5cb2"),
    weth: address!("0Bd7D308f8E1639FAb988df18A8011f41EAcAD73"),
    // Flaunch: FLAUNCH_PM is the v4 hook and the launch factory in one. It emits
    // PoolCreated per coin, and every coin trades in a PoolManager pool keyed
    // { flETH, coin, fee: 0, tickSpacing: 60, hooks: this }.
    flaunch_pm: address!("5Cf8e499C7c466C7E2cf127BDF129F57151E65Dc"),
    // flETH — 18-decimal wrapped ETH, redeemable 1:1, so flETH amounts ARE ETH
    // amounts everywhere prices and reserves are read.
    fleth: address!("00000000043C1117DAFA3A3D0C7148Eb48B30130"),
    // The ETH/flETH conversion pool's hook (first hop of every Flaunch swap).
    fleth_hooks: address!("EA22Ae03085CAf74Ac3393f9902539fbE9786888"),
    // pons v1 — emits TokenLaunched on graduation (token + its v3 pool).
    pons_factory: address!("A5aAb3F0c6EeadF30Ef1D3Eb997108E976351feB"),
    // pons v2. A launch no longer starts life as a pool: the whole supply sits
    // on a bonding CURVE, and a Uniswap v4 pool is created only at graduation,
    // seeded from what the curve collected. So a v2 launch trades in two
    // different places over its life, and `phase` on the factory record says
    // which — 0 curve, 1 swept (closed, pool not built yet), 2 pool, 3 rescued.
    //
    // v1 is a different contract with a different event; both are live, so
    // discovery watches both.
    //
    // These are the CURRENT v2 addresses, from ponsfamily's own docs. The pair
    // before them was a previous deployment: both are still on chain with
    // bytecode, which is why the mistake was invisible — the old factory simply
    // never emits, and an address that answers nothing looks the same as a
    // launchpad nobody is using. The docs are explicit that a hook binds to one
    // factory permanently and a launchpad is replaced as a whole set, so these
    // two move together or not at all.
    pons_v2_factory: address!("7eD598BcEf8bd9Edd8C97A195C6d13f40801EC7e"),
    // The v4 hook every graduated v2 pool carries. The pool's own fee is ZERO —
    // the hook charges instead, so it can split the fee under the same policy
    // the curve used rather than paying a liquidity provider that does not
    // exist.
    pons_v2_hook: address!("E5e702641Ea86F4ae6cC3cDaeD2B886f976Be044"),
    pools_launcher: address!("0000FffFBE8efE702c8703aE3477FF5dE3d319C0"),
    // pools.fun. Verified live: ~15.6KB of bytecode and hundreds of launches,
    // every one of them creating a 1% / 200-spacing Sushi V3 pool.
    pools_fun: address!("626C3d09B65bF5d1D40E0D5F25e19fa49783B3D4"),
    // Sushi's own launchpad, from sushi-labs/sushiswap's LAUNCHPAD_ADDRESS.
    // Also live, also launching into Sushi V3 — a different contract from
    // pools.fun, not a second name for it.
    sushi_launchpad: address!("104F1Ab42674565EC3DF0BFEbCcC4186f72fA7ED"),
    sushi_v3_factory: address!("E51960f1B45f1C9FB6D166E6a884F866fC70433B"),
    sushi_red_snwapper: address!("8E6fD69A77e88ee20Ba4B4fBd59DfCDA3EC0E98A"),
    sushi_route_processor: address!("0e867974275Cd31C25015C2753C9d75F9f355379"),
    usdg: address!("5fc5360D0400a0Fd4f2af552ADD042D716F1d168"),
    // Flap's Portal on Robinhood Chain (v5.14.16), from docs.flap.sh's deployed
    // addresses. Launches here graduate to a Uniswap V2 pair.
    flap_portal: address!("26605f322f7fF986f381bB9A6e3f5DAb0bEaEb09"),
    pancake_v3_factory: Address::ZERO,
    pancake_router: Address::ZERO,
};

/// Base mainnet.
///
/// Uniswap addresses from the Uniswap/contracts registry (commit 3793618).
/// The same file lists Robinhood Chain, and five of the six addresses we
/// already trade through match it exactly — which is why it is trusted for a
/// chain we cannot test by eye.
///
/// Flaunch addresses from flaunchgg-contracts' own README, Base column. Base is
/// Flaunch's home chain, so these are the canonical deployment rather than a
/// port of it.
///
/// WETH is the OP Stack predeploy. Not in the Uniswap registry — corroborated
/// instead by Flaunch's Base fork tests, which name it as ETH_TOKEN.
static BASE: Venues = Venues {
    pool_manager: address!("498581fF718922c3f8e6A244956aF099B2652b2b"),
    position_manager: address!("7C5f5A4bBd8fD63184577525326123B519429bDc"),
    state_view: address!("A3c0c9b65baD0b08107Aa264b0f3dB444b867A71"),
    universal_router: address!("6fF5693b99212Da76ad316178A184AB56D299b43"),
    v3_factory: address!("33128a8fC17869897dcE68Ed026d694621f6FDfD"),
    swap_router_02: address!("2626664c2603336E57B271c5C0b26F421741e481"),
    weth: address!("4200000000000000000000000000000000000006"),
    flaunch_pm: address!("23321f11a6d44fd1ab790044fdfde5758c902fdc"),
    fleth: address!("000000000d564d5be76f7f0d28fe52605afc7cf8"),
    fleth_hooks: address!("9e433f32bb5481a9ca7dff5b3af74a7ed041a888"),
    // pons is Robinhood Chain's launchpad and is not deployed here. Zero, not
    // omitted: discovery reads these to decide what to scan for, and a zero
    // says "not on this chain" in a way a wrong address cannot.
    pons_factory: Address::ZERO,
    pons_v2_factory: Address::ZERO,
    pons_v2_hook: Address::ZERO,
    pools_launcher: Address::ZERO,
    // pools.fun and Sushi's launchpad are Robinhood Chain only. Sushi V3 does
    // exist on Base, but nothing here routes through it yet, so zero rather
    // than an address no code path reads.
    pools_fun: Address::ZERO,
    sushi_launchpad: Address::ZERO,
    sushi_v3_factory: Address::ZERO,
    sushi_red_snwapper: Address::ZERO,
    sushi_route_processor: Address::ZERO,
    usdg: Address::ZERO,
    flap_portal: Address::ZERO,
    pancake_v3_factory: Address::ZERO,
    pancake_router: Address::ZERO,
};

/// BNB Chain (BSC) mainnet.
///
/// Uniswap addresses from the same Uniswap/contracts registry (commit
/// 3793618) that supplied Base — the "BNB Chain" rows, `labs-supported`
/// tier. The UniversalRouter is the registry's primary BNB entry, the same
/// v2.x line Base trades through, so the v4 command encoding is unchanged.
///
/// WBNB is the canonical wrapped-native token, and it plays the WETH role
/// everywhere: the quote side of every v3 pool and the wrap step of a v3 buy.
///
/// Flap is the launchpad this chain is here for. Its Portal (v5.14.16) is from
/// docs.flap.sh's deployed addresses and cross-checked against the FlapBSCFixture
/// in flap-sh's own vault example repo. Non-tax launches graduate into
/// PancakeSwap V3 (address from pancake-v3-contracts' bscMainnet deployment);
/// tax launches into PancakeSwap V2. Neither pool is traded directly — the
/// Portal keeps routing a graduated token — but the V3 factory is recorded so
/// a graduated pool's Swap tape can be read by address.
///
/// pons, pools.trade, pools.fun, Sushi's launchpad and Flaunch are not deployed
/// here: zero, so discovery does not scan for events that cannot be emitted.
static BNB: Venues = Venues {
    pool_manager: address!("28e2Ea090877bF75740558f6BFB36A5ffeE9e9dF"),
    position_manager: address!("7A4a5c919aE2541AeD11041A1AEeE68f1287f95b"),
    state_view: address!("d13Dd3D6E93f276FAfc9Db9E6BB47C1180aeE0c4"),
    universal_router: address!("91BF3bfAEf8D771A74E1A8fE460b3EE646b2e588"),
    v3_factory: address!("dB1d10011AD0Ff90774D0C6Bb92e5C5c8b4461F7"),
    swap_router_02: address!("B971eF87ede563556b2ED4b1C0b0019111Dd85d2"),
    weth: address!("bb4CdB9CBd36B01bD1cBaEBF2De08d9173bc095c"),
    flaunch_pm: Address::ZERO,
    fleth: Address::ZERO,
    fleth_hooks: Address::ZERO,
    pons_factory: Address::ZERO,
    pons_v2_factory: Address::ZERO,
    pons_v2_hook: Address::ZERO,
    pools_launcher: Address::ZERO,
    pools_fun: Address::ZERO,
    sushi_launchpad: Address::ZERO,
    sushi_v3_factory: Address::ZERO,
    sushi_red_snwapper: Address::ZERO,
    sushi_route_processor: Address::ZERO,
    usdg: Address::ZERO,
    flap_portal: address!("e2cE6ab80874Fa9Fa2aAE65D277Dd6B8e65C9De0"),
    pancake_v3_factory: address!("0BFbCF9fa4f9C56B0F40a671Ad40E0805A091865"),
    pancake_router: address!("13f4EA83D0bd40E75C8222255bc855a974568Dd4"),
};

#[allow(dead_code)] // the set reads as a set; not every id is matched on
pub const ROBINHOOD_MAINNET: u64 = 4663;
pub const BASE_MAINNET: u64 = 8453;
pub const BNB_MAINNET: u64 = 56;

/// The addresses for the chain currently selected.
pub fn venues() -> &'static Venues {
    match crate::chain_id() {
        BASE_MAINNET => &BASE,
        BNB_MAINNET => &BNB,
        _ => &ROBINHOOD,
    }
}

/// The native gas token's ticker on the selected chain.
///
/// Every EVM chain here prices launches in its gas token, and the code calls
/// that side "ETH" throughout — `Quote::Eth`, `bot.eth`, `pooled_eth`. On BNB
/// Chain the same slot holds BNB, and the maths are identical: 18 decimals,
/// wrapped by `weth()`, sent as `value`. Only the label differs, so only the
/// label is chain-aware. Anything a person reads goes through this; the
/// internal names stay as they are.
pub fn native_sym() -> &'static str {
    match crate::chain_id() {
        BNB_MAINNET => "BNB",
        _ => "ETH",
    }
}

/// CoinGecko id of the native gas token — what the USD feed is asked for.
pub fn native_cg_id() -> &'static str {
    match crate::chain_id() {
        BNB_MAINNET => "binancecoin",
        _ => "ethereum",
    }
}

/// Seconds per block on the selected chain, for turning a block window into
/// a rate and a block age into a time. Robinhood Chain runs ~10 blocks a
/// second; Base ships one every 2s; BNB Chain every 0.75s since Maxwell.
pub fn secs_per_block() -> f64 {
    match crate::chain_id() {
        BASE_MAINNET => 2.0,
        BNB_MAINNET => 0.75,
        _ => 0.1,
    }
}

pub fn pool_manager() -> Address { venues().pool_manager }
pub fn position_manager() -> Address { venues().position_manager }
pub fn state_view() -> Address { venues().state_view }
pub fn universal_router() -> Address { venues().universal_router }
pub fn v3_factory() -> Address { venues().v3_factory }
pub fn swap_router_02() -> Address { venues().swap_router_02 }
pub fn weth() -> Address { venues().weth }
pub fn pools_launcher() -> Address { venues().pools_launcher }
pub fn pools_fun() -> Address { venues().pools_fun }
pub fn sushi_launchpad() -> Address { venues().sushi_launchpad }
pub fn sushi_v3_factory() -> Address { venues().sushi_v3_factory }
pub fn sushi_red_snwapper() -> Address { venues().sushi_red_snwapper }
pub fn sushi_route_processor() -> Address { venues().sushi_route_processor }
pub fn usdg() -> Address { venues().usdg }
pub fn flaunch_pm() -> Address { venues().flaunch_pm }
pub fn fleth() -> Address { venues().fleth }
pub fn fleth_hooks() -> Address { venues().fleth_hooks }
pub fn pons_factory() -> Address { venues().pons_factory }
pub fn pons_v2_factory() -> Address { venues().pons_v2_factory }
pub fn pons_v2_hook() -> Address { venues().pons_v2_hook }
pub fn flap_portal() -> Address { venues().flap_portal }
pub fn pancake_v3_factory() -> Address { venues().pancake_v3_factory }
pub fn pancake_router() -> Address { venues().pancake_router }

/// PancakeSwap V3's fee tiers (hundredths of a bip) and their tick spacings.
/// Not Uniswap's: 2500 (0.25%) replaces 3000, and its spacing is 50.
pub const PANCAKE_V3_FEES: [u32; 4] = [10_000, 2_500, 500, 100];

/// Flap's protocol rate on every bonding-curve buy and sell, in basis points:
/// 1% on BNB Chain and Robinhood. Display and off-chain estimates only — the
/// Portal's own `quoteExactInput` is what a trade is sized from, and it
/// already includes this and any per-token tax.
pub const FLAP_FEE_BPS: u32 = 100;

// Existing tokens placed straight into a v2-style pool, skipping the curve.
// Nothing reads these yet; they are recorded so the addresses are not looked up
// again when something does.
#[allow(dead_code)]
pub const PONS_MIGRATION_FACTORY: Address = address!("050e5C224466e2d377a7E555E139D51268239b39");
#[allow(dead_code)]
pub const PONS_MIGRATION_HOOK: Address = address!("107251FFCC1fc808643DC8dA345e901f59EC2044");

// Deployed deterministically — the same address on every chain it exists on.
pub const PERMIT2: Address = address!("000000000022D473030F116dDEE9F6B43aC78BA3");

pub const FLAUNCH_TICK_SPACING: i32 = 60;
// The Flaunch swap fee is charged by the hook, not the pool (lpFee reads 0),
// so quotes need it supplied out-of-band: ~1% standard, in hundredths of a bip.
// Display/estimate only — PoolKey and PathKey carry the real on-chain fee, 0.
pub const FLAUNCH_FEE_EST: u32 = 10_000;

// SwapRouter02 recipient sentinels for multicall chaining.
pub const ADDRESS_THIS: Address = address!("0000000000000000000000000000000000000002");

sol! {
    #[sol(rpc)]
    interface IStateView {
        function getSlot0(bytes32 poolId) external view returns (uint160 sqrtPriceX96, int24 tick, uint24 protocolFee, uint24 lpFee);
        function getLiquidity(bytes32 poolId) external view returns (uint128 liquidity);
    }

    #[sol(rpc)]
    interface IERC20 {
        function balanceOf(address owner) external view returns (uint256);
        function totalSupply() external view returns (uint256);
        function approve(address spender, uint256 value) external returns (bool);
        function transfer(address to, uint256 value) external returns (bool);
        function allowance(address owner, address spender) external view returns (uint256);
        function symbol() external view returns (string);
        function decimals() external view returns (uint8);
    }

    #[sol(rpc)]
    interface IPoolManager {
        event Initialize(bytes32 indexed id, address indexed currency0, address indexed currency1, uint24 fee, int24 tickSpacing, address hooks, uint160 sqrtPriceX96, int24 tick);
        function initialize(PoolKey key, uint160 sqrtPriceX96) external returns (int24 tick);
    }

    // ---- pools.trade (Uniswap's launchpad) ----
    #[sol(rpc)]
    interface ILiquidityLauncher {
        event TokenCreated(address indexed tokenAddress);
        event TokenDistributed(address indexed tokenAddress, address indexed strategy, uint256 amount);
    }

    // ---- pools.fun (PartyFactory) ----
    //
    // Declared in the SAME order as the Solidity source, because that order is
    // what decides both which fields are topics and how the data words are
    // laid out. `creator` is the THIRD indexed field even though it is the
    // fourth parameter, so topic3 is the creator and `deployer` rides in the
    // data — reading topic3 as the deployer happens to work only because the
    // contract requires `creator == msg.sender`.
    #[sol(rpc)]
    interface IPartyFactory {
        event TokenLaunched(
            address indexed token,
            address indexed pool,
            address pairedAsset,
            address indexed creator,
            address deployer,
            address feeRecipient,
            int24 startTick,
            string metadataUri,
            uint256 devBuyAmountOut
        );
        function allowedPairedAsset(address asset) external view returns (bool);
    }

    // ---- Sushi's own launchpad ----
    //
    // A different contract from pools.fun with a different TokenLaunched, both
    // live and both landing in Sushi V3 pools. Kept apart so a row can say
    // which launchpad it came from.
    #[sol(rpc)]
    interface ISushiLaunchpad {
        event TokenLaunched(
            address indexed creator,
            address indexed token,
            address indexed pool,
            address quoteToken,
            int24 startTick,
            string name,
            string symbol,
            uint16 reserveBps,
            uint256 reserveAmount,
            uint64 reserveUnlockAt,
            uint16 initialSushiFeeBps
        );
    }

    // ---- Sushi V3 ----
    #[sol(rpc)]
    interface ISushiV3Factory {
        function getPool(address tokenA, address tokenB, uint24 fee) external view returns (address);
    }

    #[sol(rpc)]
    interface ISushiV3Pool {
        function slot0() external view returns (uint160 sqrtPriceX96, int24 tick, uint16 observationIndex, uint16 observationCardinality, uint16 observationCardinalityNext, uint8 feeProtocol, bool unlocked);
        function liquidity() external view returns (uint128);
        function token0() external view returns (address);
        function token1() external view returns (address);
        function fee() external view returns (uint24);
    }

    // Sushi's swap entry point. RedSnwapper pulls the input, hands a route to
    // the RouteProcessor, and enforces `amountOutMin` on what actually lands
    // with the recipient — so it, not the RouteProcessor, is the approval
    // target for a sell.
    #[sol(rpc)]
    interface IRedSnwapper {
        function snwap(address tokenIn, uint256 amountIn, address recipient, address tokenOut, uint256 amountOutMin, address executor, bytes executorData) external payable returns (uint256 amountOut);
    }

    // The executor RedSnwapper calls. `takeSurplus` MUST be false: with it set
    // the processor forwards only `amountOutMin` to the recipient and keeps
    // the remainder, which silently donates the whole difference between the
    // quote and the fill.
    #[sol(rpc)]
    interface ISushiRouteProcessor {
        function processRoute(address tokenIn, uint256 amountIn, address tokenOut, uint256 amountOutMin, address to, bytes route, bool takeSurplus, uint32 referralCode) external payable returns (uint256 amountOut);
    }

    // The uerc20-factory's creation event, emitted in the same transaction as
    // the launcher's. Nothing is indexed; the metadata rides in the data.
    struct UERC20Metadata {
        string description;
        string website;
        string image;
        bytes extraData;
    }

    interface IUERC20Factory {
        event TokenCreated(address tokenAddress, UERC20Metadata metadata);
    }

    #[sol(rpc)]
    interface IUERC20 {
        function tokenURI() external view returns (string memory);
    }

    // The continuous clearing auction a crowd launch runs before it has a
    // pool. One contract per launch; bids go straight to it.
    #[sol(rpc)]
    interface ICCA {
        event BidSubmitted(uint256 indexed bidId, address indexed owner, uint256 maxPrice, uint128 amount);
        function submitBid(uint256 maxPrice, uint128 amount, address owner, uint256 prevTickPrice, bytes hookData) external payable returns (uint256 bidId);
        function exitBid(uint256 bidId) external;
        function claimTokensBatch(address owner, uint256[] bidIds) external;
        function floorPrice() external view returns (uint256);
        function tickSpacing() external view returns (uint256);
        function clearingPrice() external view returns (uint256);
        function isGraduated() external view returns (bool);
        function endBlock() external view returns (uint256);
    }

    // ---- Pons launchpad ----
    #[sol(rpc)]
    interface IPonsFactory {
        // Emitted when a launch is CREATED. pons deploys the token and its
        // WETH pool in one transaction — the docs are explicit that there is no
        // bonding curve and no migration — so a coin is tradeable from this
        // event onward. `TokenLaunched` below fires later, when enough WETH has
        // paired for it to graduate, and trading continues in the same pool.
        //
        // Watching only the second one meant a coin was invisible here for its
        // whole pre-graduation life, which is most of the life anyone trades.
        // The pool address is absent because it is derivable: getPool(token,
        // WETH, 10000) on the v3 factory named in topic 3.
        event TokenDeployed(
            address indexed token,
            address indexed deployer,
            address indexed dexFactory,
            address pairToken,
            uint256 launchConfigId,
            uint256 initialBuyAmount
        );
        // Graduation is a STATUS, not an event — the docs are explicit that
        // nothing is emitted and integrators should poll. (paired, threshold,
        // graduatedAt): threshold defaults to 4.2 ETH, graduatedAt is 0 until
        // it happens.
        function graduationStatus(address token) external view returns (uint256 paired, uint256 threshold, uint256 graduatedAt);
        event TokenLaunched(
            address indexed token,
            address indexed deployer,
            address indexed dexFactory,
            address pairToken,
            address pool,
            uint256 dexId,
            uint256 launchConfigId,
            uint256 positionId,
            uint256 restrictionsEndBlock,
            uint256 initialBuyAmount
        );
    }

    // Pons launch token — on-chain socials/metadata (for a completeness score).
    #[sol(rpc)]
    interface IPonsToken {
        function logo() external view returns (string);
        function description() external view returns (string);
        function socials() external view returns (string twitter, string telegram, string discord, string website, string farcaster);
    }

    // ---- Flaunch launchpad ----
    // Launch parameters echoed in PoolCreated. Robinhood's multichain deploy
    // has no fair-launch phase, so a pool trades as soon as it exists (unless
    // flaunchAt schedules it later).
    struct FlaunchParams {
        string name;
        string symbol;
        string tokenUri;
        uint256 premineAmount;
        address creator;
        uint24 creatorFeeAllocation;
        uint256 flaunchAt;
        bytes initialPriceParams;
        bytes feeCalculatorParams;
    }

    #[sol(rpc)]
    interface IFlaunchPositionManager {
        event PoolCreated(
            bytes32 indexed _poolId,
            address _memecoin,
            address _memecoinTreasury,
            uint256 _tokenId,
            bool _currencyFlipped,
            uint256 _flaunchFee,
            FlaunchParams _params
        );
        // Empty answer (a token Flaunch never launched) reads tickSpacing == 0.
        function poolKey(address _token) external view returns (PoolKey key);
    }

    // ---- pons v2 ----
    // A DIFFERENT event from v1's TokenLaunched, so the two are told apart by
    // topic0 rather than by address alone. `curve` is where the launch trades
    // until it graduates; there is no pool to read before then.
    #[sol(rpc)]
    interface IPonsV2Factory {
        event TokenLaunched(
            address indexed token,
            address indexed curve,
            address indexed deployer,
            address pairToken,
            uint256 launchConfigId,
            uint256 graduationThreshold
        );
        function getLaunchedToken(address token) external view returns (PonsV2Launch);
        function getLaunchConfig(uint256 id) external view returns (uint256 supply, uint256 curveFeeBps, uint256 phantomQuote, uint256 graduationThreshold, uint24 poolFee, int24 tickSpacing, bool enabled);
    }

    // The factory's record of a launch. `phase` is authoritative for routing —
    // do not infer it from balances or events.
    struct PonsV2Launch {
        address token;
        address curve;
        address deployer;
        address creatorFeeRecipient;
        address pairToken;
        uint256 graduationThreshold;
        uint24 poolFee;
        int24 tickSpacing;
        uint16 creatorTaxBps;
        bool buybackEnabled;
        uint8 phase;
        uint256 sweptQuote;
        uint256 sweptTokens;
        uint256 sweptAt;
        bool exists;
    }

    // The bonding curve a v2 launch trades on before graduation. `quoteReserve`
    // includes a PHANTOM balance that sets the opening price without anyone
    // depositing up front, so it always reads higher than what was actually
    // collected — price is quoteReserve/tokenReserve, funds raised is
    // realQuoteReserve.
    #[sol(rpc)]
    interface IPonsCurve {
        event CurveBuy(address indexed buyer, address indexed recipient, uint256 quoteIn, uint256 tokensOut, uint256 fee, uint256 tax);
        event CurveSell(address indexed seller, address indexed recipient, uint256 tokensIn, uint256 quoteOut, uint256 fee, uint256 tax);
        function getReserves() external view returns (uint256 quoteReserve, uint256 tokenReserve);
        function realQuoteReserve() external view returns (uint256);
        function graduationThreshold() external view returns (uint256);
        function sellableTokens() external view returns (uint256);
        function readyToGraduate() external view returns (bool);
        function graduated() external view returns (bool);
        function feeBps() external view returns (uint256);
        function creatorTaxBps() external view returns (uint256);
        function currentSnipeTaxBps(address recipient) external view returns (uint256);
        function isNativeQuote() external view returns (bool);
        function pairToken() external view returns (address);
        function buy(uint256 quoteIn, uint256 minTokensOut, address recipient) external payable returns (uint256 tokensOut);
        function sell(uint256 tokensIn, uint256 minQuoteOut, address recipient) external returns (uint256 quoteOut);
    }

    // ---- Uniswap v3 ----
    #[sol(rpc)]
    interface IV3Factory {
        function getPool(address tokenA, address tokenB, uint24 fee) external view returns (address pool);
    }

    #[sol(rpc)]
    interface IV3Pool {
        function slot0() external view returns (uint160 sqrtPriceX96, int24 tick, uint16 observationIndex, uint16 observationCardinality, uint16 observationCardinalityNext, uint8 feeProtocol, bool unlocked);
        function liquidity() external view returns (uint128);
        function token0() external view returns (address);
        function token1() external view returns (address);
        function fee() external view returns (uint24);
    }

    /// PancakeSwap V3 pool. The same slot0/liquidity shape as Uniswap v3 —
    /// with ONE difference that matters to a decoder: `feeProtocol` is a
    /// uint32 (two packed uint16s), not a uint8, and a Pancake pool's word
    /// there routinely exceeds 255. Decoding it as Uniswap's uint8 fails
    /// validation, which read as "this pool has no price".
    #[sol(rpc)]
    interface IPancakeV3Pool {
        function slot0() external view returns (uint160 sqrtPriceX96, int24 tick, uint16 observationIndex, uint16 observationCardinality, uint16 observationCardinalityNext, uint32 feeProtocol, bool unlocked);
        function liquidity() external view returns (uint128);
        function token0() external view returns (address);
        function token1() external view returns (address);
        function fee() external view returns (uint24);
        // Two protocol-fee words after Uniswap's five, so a different topic0;
        // the first five data words decode exactly as a Uniswap v3 Swap.
        event Swap(address indexed sender, address indexed recipient, int256 amount0, int256 amount1, uint160 sqrtPriceX96, uint128 liquidity, int24 tick, uint128 protocolFeesToken0, uint128 protocolFeesToken1);
    }

    /// Uniswap V2 pair (and its forks — PancakeSwap V2 on BNB Chain, the
    /// native V2 fork on Robinhood Chain). Read-only: a tax-token Flap launch
    /// graduates here, and its trades still route through the Portal, but the
    /// tape needs the pair's Swap and its reserves for a price.
    #[sol(rpc)]
    interface IV2Pair {
        function getReserves() external view returns (uint112 reserve0, uint112 reserve1, uint32 blockTimestampLast);
        function token0() external view returns (address);
        function token1() external view returns (address);
        event Swap(address indexed sender, uint256 amount0In, uint256 amount1In, uint256 amount0Out, uint256 amount1Out, address indexed to);
    }

    // ---- Flap (flap.sh) Portal ----
    //
    // One contract is the launchpad, the bonding curve for every launch and
    // the router: `newToken*` creates, `swapExactInput` trades (on the curve
    // and, after graduation, through the DEX pool the Portal migrated to), and
    // `getTokenV7` reads state. From flap-sh's published IPortal.sol
    // (v5.14.16); the enum-typed fields are declared as uint8 here, which is
    // ABI-identical and — like the Portal's own `getTokenV8Safe` — does not
    // break decoding when a future upgrade adds an enum value.
    //
    // NOTE the trade events index NOTHING: `token` rides in the data. A tape
    // for one launch has to read every trade on the Portal in the window and
    // filter, and a per-token log filter is not possible.
    #[sol(rpc)]
    interface IFlapPortal {
        event TokenCreated(uint256 ts, address creator, uint256 nonce, address token, string name, string symbol, string meta);
        event TokenBought(uint256 ts, address token, address buyer, uint256 amount, uint256 eth, uint256 fee, uint256 postPrice);
        event TokenSold(uint256 ts, address token, address seller, uint256 amount, uint256 eth, uint256 fee, uint256 postPrice);
        // `pool` is the real pool for V2/V3 migrators; for the CL migrators it
        // is the vault/PoolManager and FlapTokenCLPoolCreated carries the id.
        event LaunchedToDEX(address token, address pool, uint256 amount, uint256 eth);
        event FlapTokenCLPoolCreated(address token, bytes32 poolId, uint160 sqrtPriceX96);
        event FlapTokenCirculatingSupplyChanged(address token, uint256 newSupply);
        event FlapTokenProgressChanged(address token, uint256 newProgress);
        event TokenQuoteSet(address token, address quoteToken);
        event FlapTokenTaxSet(address token, uint256 tax);

        struct FlapTokenStateV7 {
            uint8 status;            // TokenStatus: 0 Invalid, 1 Tradable, 2/3 obsolete, 4 DEX, 5 Staged
            uint256 reserve;         // quote held by the curve
            uint256 circulatingSupply;
            uint256 price;           // quote per token, wad
            uint8 tokenVersion;      // TokenVersion: 4/5/6 are the tax tokens
            uint256 r;
            uint256 h;
            uint256 k;
            uint256 dexSupplyThresh; // circulating supply at which it graduates
            address quoteTokenAddress; // zero = native gas token
            bool nativeToQuoteSwapEnabled;
            bytes32 extensionID;
            uint256 taxRate;         // bps; 0 = not a tax token
            address pool;            // the DEX pool once graduated, else zero
            uint256 progress;        // wad, 1e18 = 100%
            uint8 lpFeeProfile;
            uint8 dexId;
        }
        // Reverts (custom error) for a token the Portal never launched.
        function getTokenV7(address token) external view returns (FlapTokenStateV7 state);

        struct FlapQuoteExactInputParams {
            address inputToken;  // zero = native
            address outputToken; // zero = native
            uint256 inputAmount;
        }
        // Not a view; call it with eth_call and `from` set to the buyer —
        // a per-origin buy quota, where a launch has one, is priced in.
        function quoteExactInput(FlapQuoteExactInputParams params) external returns (uint256 outputAmount);

        struct FlapExactInputParams {
            address inputToken;
            address outputToken;
            uint256 inputAmount;
            uint256 minOutputAmount;
            bytes permitData; // empty: sells use a plain approval to the Portal
        }
        function swapExactInput(FlapExactInputParams params) external payable returns (uint256 outputAmount);

        // Per-tx.origin cumulative buy cap on the curve; both zero = no cap.
        function maxBuyPerOrigin(address token) external view returns (uint16 bps, uint256 maxBuyAmount);
        function buyQuotaOf(address token, address origin) external view returns (uint256 bought, uint256 remaining);
    }

    struct V3ExactInputSingleParams {
        address tokenIn;
        address tokenOut;
        uint24 fee;
        address recipient;
        uint256 amountIn;
        uint256 amountOutMinimum;
        uint160 sqrtPriceLimitX96;
    }

    #[sol(rpc)]
    interface ISwapRouter02 {
        function exactInputSingle(V3ExactInputSingleParams params) external payable returns (uint256 amountOut);
        // The deadline form ONLY: the bare `multicall(bytes[])` leaves a signed swap
        // valid for the life of its nonce, so it is not declared at all.
        function multicall(uint256 deadline, bytes[] data) external payable returns (bytes[] results);
        function unwrapWETH9(uint256 amountMinimum, address recipient) external payable;
    }

    #[sol(rpc)]
    interface IPermit2 {
        function approve(address token, address spender, uint160 amount, uint48 expiration) external;
        function allowance(address user, address token, address spender) external view returns (uint160 amount, uint48 expiration, uint48 nonce);
    }

    #[sol(rpc)]
    interface IUniversalRouter {
        function execute(bytes commands, bytes[] inputs, uint256 deadline) external payable;
    }

    #[sol(rpc)]
    interface IPositionManager {
        function modifyLiquidities(bytes unlockData, uint256 deadline) external payable;
        function nextTokenId() external view returns (uint256);
        function ownerOf(uint256 tokenId) external view returns (address);
        function balanceOf(address owner) external view returns (uint256);
        // `info` is bit-packed; see `engine::position_ticks` for the layout.
        // Needed to price a burn: without the position's range there is no way
        // to say what it should return, and no way to set a minimum.
        function getPoolAndPositionInfo(uint256 tokenId) external view returns (PoolKey poolKey, uint256 info);
        function getPositionLiquidity(uint256 tokenId) external view returns (uint128 liquidity);
    }

    // v4 PoolKey and the v4 Router exact-input params (for planner encoding).
    struct PoolKey {
        address currency0;
        address currency1;
        uint24 fee;
        int24 tickSpacing;
        address hooks;
    }

    struct ExactInputSingleParams {
        PoolKey poolKey;
        bool zeroForOne;
        uint128 amountIn;
        uint128 amountOutMinimum;
        uint256 minHopPriceX36;
        bytes hookData;
    }

    // Multi-hop exact-in (SWAP_EXACT_IN). Each PathKey names the currency the
    // hop lands on plus the pool that gets it there. minHopPriceX36 is the
    // Robinhood router's per-hop limit extension; empty means no limits.
    struct PathKey {
        address intermediateCurrency;
        uint24 fee;
        int24 tickSpacing;
        address hooks;
        bytes hookData;
    }

    struct ExactInputParams {
        address currencyIn;
        PathKey[] path;
        uint256[] minHopPriceX36;
        uint128 amountIn;
        uint128 amountOutMinimum;
    }

    struct MintPositionParams {
        PoolKey poolKey;
        int24 tickLower;
        int24 tickUpper;
        uint256 liquidity;
        uint128 amount0Max;
        uint128 amount1Max;
        address owner;
        bytes hookData;
    }
}

// Universal Router command + v4 planner action bytes.
pub const V4_SWAP: u8 = 0x10;
pub const SWAP_EXACT_IN_SINGLE: u8 = 0x06;
pub const SWAP_EXACT_IN: u8 = 0x07; // multi-hop exact-in (PathKey route)
pub const SETTLE_ALL: u8 = 0x0c;
pub const TAKE_ALL: u8 = 0x0f;
#[cfg(feature = "liquidity")]
pub const MINT_POSITION: u8 = 0x02;
#[cfg(feature = "liquidity")]
pub const SETTLE_PAIR: u8 = 0x0d;
#[cfg(feature = "liquidity")]
pub const SWEEP: u8 = 0x14;
#[cfg(feature = "liquidity")]
pub const BURN_POSITION: u8 = 0x03;
#[cfg(feature = "liquidity")]
pub const TAKE_PAIR: u8 = 0x11;

#[cfg(test)]
mod venue_tests {
    use super::*;

    /// A chain's table must be complete for what that chain HAS. A zero where a
    /// contract exists routes a swap at nothing; the whole point of the table
    /// Pinned to the topics observed in live Robinhood Chain logs, so an ABI
    /// edit that silently changes a signature fails here instead of making the
    /// launcher gone quiet.
    #[test]
    fn pools_trade_event_topics_match_the_chain() {
        use alloy::sol_types::SolEvent;
        assert_eq!(
            format!("{:#x}", ILiquidityLauncher::TokenCreated::SIGNATURE_HASH),
            "0x2e2b3f61b70d2d131b2a807371103cc98d51adcaa5e9a8f9c32658ad8426e74e"
        );
        assert_eq!(
            format!("{:#x}", IUERC20Factory::TokenCreated::SIGNATURE_HASH),
            "0x4ef8284ecf42d4cd19686572ffd87f630858c82398911e776cb831de35eddbf4"
        );
        assert_eq!(
            format!("{:#x}", IPoolManager::Initialize::SIGNATURE_HASH),
            "0xdd466e674ea557f56295e2d0218a125ea4b4f0f6f3307b95f85e6110838d6438"
        );
    }

    /// is that this is checkable rather than discovered by a failed trade.
    #[test]
    fn every_chain_names_the_venues_it_trades_through() {
        // The Uniswap stack every chain trades through.
        for (name, v) in [("robinhood", &ROBINHOOD), ("base", &BASE), ("bnb", &BNB)] {
            for (what, a) in [
                ("pool_manager", v.pool_manager),
                ("position_manager", v.position_manager),
                ("state_view", v.state_view),
                ("universal_router", v.universal_router),
                ("v3_factory", v.v3_factory),
                ("swap_router_02", v.swap_router_02),
                ("weth", v.weth),
            ] {
                assert!(!a.is_zero(), "{name} has no {what}");
            }
        }
        // Flaunch lives on Robinhood and Base, not BNB.
        for (name, v) in [("robinhood", &ROBINHOOD), ("base", &BASE)] {
            for (what, a) in [("flaunch_pm", v.flaunch_pm), ("fleth", v.fleth), ("fleth_hooks", v.fleth_hooks)] {
                assert!(!a.is_zero(), "{name} has no {what}");
            }
        }
        assert!(BNB.flaunch_pm.is_zero(), "flaunch is not on bnb; a nonzero address would be scanned");
        // Flap on Robinhood and BNB; PancakeSwap on BNB only, and it comes as
        // a set — a factory without a router finds pools it cannot trade.
        assert!(!ROBINHOOD.flap_portal.is_zero());
        assert!(!BNB.flap_portal.is_zero());
        assert!(BASE.flap_portal.is_zero());
        assert!(!BNB.pancake_v3_factory.is_zero() && !BNB.pancake_router.is_zero());
        assert!(ROBINHOOD.pancake_v3_factory.is_zero() && ROBINHOOD.pancake_router.is_zero());
    }

    /// Chains must not share an address by accident — a copy-paste from one
    /// table into another is the likeliest way this file goes wrong, and it
    /// would send one chain's trades at another chain's contracts.
    #[test]
    fn the_chains_do_not_share_addresses() {
        let of = |v: &Venues| [
            v.pool_manager, v.position_manager, v.state_view, v.universal_router,
            v.v3_factory, v.swap_router_02, v.weth, v.flaunch_pm, v.fleth, v.fleth_hooks,
            v.flap_portal, v.pancake_v3_factory, v.pancake_router,
        ];
        let (r, b, n) = (of(&ROBINHOOD), of(&BASE), of(&BNB));
        for (i, x) in b.iter().enumerate().filter(|(_, x)| !x.is_zero()) {
            assert!(!r.contains(x), "base slot {i} carries a Robinhood address: {x}");
        }
        for (i, x) in n.iter().enumerate().filter(|(_, x)| !x.is_zero()) {
            assert!(!r.contains(x), "bnb slot {i} carries a Robinhood address: {x}");
            assert!(!b.contains(x), "bnb slot {i} carries a Base address: {x}");
        }
    }

    /// The Flap event topics, pinned. `token` is NOT indexed in any of them,
    /// which is why the tape filters by topic0 and reads the address from the
    /// data — a filter by topic1 would silently match nothing.
    #[test]
    fn flap_topics_are_pinned() {
        use alloy::sol_types::SolEvent;
        assert_eq!(
            format!("{:#x}", IFlapPortal::TokenCreated::SIGNATURE_HASH),
            "0x504e7f360b2e5fe33cbaaae4c593bc55305328341bf79009e43e0e3b7f699603"
        );
        assert_eq!(
            format!("{:#x}", IFlapPortal::TokenBought::SIGNATURE_HASH),
            "0xa800a2038683844fac66747f771bfdfae862eb28b16bcfa387afa9fbacce8ff7"
        );
        assert_eq!(
            format!("{:#x}", IFlapPortal::TokenSold::SIGNATURE_HASH),
            "0x03a4693e592f5e75dc7c136acb39b146d2b4966c0e509c34f362dee02b3b861a"
        );
        assert_eq!(
            format!("{:#x}", IFlapPortal::LaunchedToDEX::SIGNATURE_HASH),
            "0x6e4f47630b8745b8cacbd44f42a8a33e7eea7cc08ef22fc7630f4f385784ff7d"
        );
        // Pancake's Swap is not Uniswap's: two more words, another topic.
        assert_eq!(
            format!("{:#x}", IPancakeV3Pool::Swap::SIGNATURE_HASH),
            "0x19b47279256b2a23a1665c810c8d55a1758940ee09377d4f8d26497a3577dc83"
        );
        assert_eq!(
            format!("{:#x}", IV2Pair::Swap::SIGNATURE_HASH),
            "0xd78ad95fa46c994b6551d0da85fc275fe613ce37657fb8d5e3d130840159d822"
        );
    }

    /// pons is Robinhood's launchpad. Base must say so with a zero rather than
    /// inheriting an address that means nothing there.
    #[test]
    fn base_claims_no_pons() {
        assert!(BASE.pons_factory.is_zero());
        assert!(BASE.pons_v2_factory.is_zero());
        assert!(BASE.pons_v2_hook.is_zero());
        assert!(!ROBINHOOD.pons_factory.is_zero(), "and Robinhood still has it");
    }
}
