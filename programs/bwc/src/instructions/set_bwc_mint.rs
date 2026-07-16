use anchor_lang::prelude::*;
use anchor_spl::token::Mint;

use crate::{constants::*, error::BwcError, state::*};

/// Owner-gated repoint of `config.bwc_mint` to a different external mint —
/// e.g. correcting a devnet Config that was initialized against a mint with
/// the wrong decimals. Does NOT touch any already-created BWC token account
/// (agent_reserve, agent reward vaults) — those stay bound to whatever mint
/// they were created with and must be closed + recreated separately (see
/// `close_config_token_account` / `init_agent_reserve` /
/// `init_agent_reward_vault`) before they can hold the new mint's tokens.
#[derive(Accounts)]
pub struct SetBwcMint<'info> {
    pub owner: Signer<'info>,

    #[account(mut, seeds = [CONFIG_SEED], bump = config.bump, has_one = owner @ BwcError::Unauthorized)]
    pub config: Account<'info, Config>,

    pub new_bwc_mint: Account<'info, Mint>,
}

pub fn set_bwc_mint(ctx: Context<SetBwcMint>) -> Result<()> {
    require!(ctx.accounts.new_bwc_mint.decimals == 8, BwcError::WrongDecimals);
    ctx.accounts.config.bwc_mint = ctx.accounts.new_bwc_mint.key();
    Ok(())
}
