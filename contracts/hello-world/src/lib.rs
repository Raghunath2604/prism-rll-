#![allow(non_snake_case)]
#![no_std]
use soroban_sdk::{contract, contracttype, contractimpl, log, Env, Symbol, String, Address, symbol_short};

// L-Token structure representing a tokenized liability
#[contracttype]
#[derive(Clone)]
pub struct LToken {
    pub token_id: u64,
    pub issuer: Address,
    pub liability_type: String,  // e.g., "LOAN", "INSURANCE", "REVENUE"
    pub principal_amount: i128,
    pub remaining_amount: i128,
    pub issue_time: u64,
    pub maturity_time: u64,
    pub is_active: bool,
    pub collateral_locked: i128,
    pub oracle_verified: bool,
}

// Global statistics for the protocol
#[contracttype]
#[derive(Clone)]
pub struct ProtocolStats {
    pub total_tokens: u64,
    pub active_tokens: u64,
    pub total_volume: i128,
    pub total_collateral: i128,
}

// Symbol constants
const TOKEN_COUNT: Symbol = symbol_short!("T_COUNT");
const STATS: Symbol = symbol_short!("STATS");

// Mapping token_id to L-Token
#[contracttype]
pub enum TokenBook {
    Token(u64)
}

#[contract]
pub struct PrismContract;

#[contractimpl]
impl PrismContract {
    
    /// Issues a new L-Token representing a real-world liability
    /// Returns the unique token_id
    pub fn issue_liability(
        env: Env, 
        issuer: Address,
        liability_type: String,
        principal_amount: i128,
        maturity_days: u64,
        collateral_amount: i128
    ) -> u64 {
        // Require authentication from issuer
        issuer.require_auth();
        
        // Get and increment token counter
        let mut token_count: u64 = env.storage().instance().get(&TOKEN_COUNT).unwrap_or(0);
        token_count += 1;
        
        let current_time = env.ledger().timestamp();
        let maturity_time = current_time + (maturity_days * 86400); // Convert days to seconds
        
        // Create new L-Token
        let ltoken = LToken {
            token_id: token_count,
            issuer: issuer.clone(),
            liability_type: liability_type.clone(),
            principal_amount,
            remaining_amount: principal_amount,
            issue_time: current_time,
            maturity_time,
            is_active: true,
            collateral_locked: collateral_amount,
            oracle_verified: false,
        };
        
        // Update protocol statistics
        let mut stats = Self::view_protocol_stats(env.clone());
        stats.total_tokens += 1;
        stats.active_tokens += 1;
        stats.total_volume += principal_amount;
        stats.total_collateral += collateral_amount;
        
        // Store L-Token and stats
        env.storage().instance().set(&TokenBook::Token(token_count), &ltoken);
        env.storage().instance().set(&STATS, &stats);
        env.storage().instance().set(&TOKEN_COUNT, &token_count);
        
        env.storage().instance().extend_ttl(100000, 100000);
        
        log!(&env, "L-Token issued with ID: {}", token_count);
        token_count
    }
    
    /// Oracle verification function - marks a liability as verified
    /// In production, this would require M-of-N oracle signatures
    pub fn verify_liability(env: Env, token_id: u64, oracle: Address) {
        // Require oracle authentication
        oracle.require_auth();
        
        let mut ltoken = Self::view_token(env.clone(), token_id);
        
        if ltoken.is_active && !ltoken.oracle_verified {
            ltoken.oracle_verified = true;
            
            env.storage().instance().set(&TokenBook::Token(token_id), &ltoken);
            env.storage().instance().extend_ttl(100000, 100000);
            
            log!(&env, "L-Token {} verified by oracle", token_id);
        } else {
            log!(&env, "Token already verified or inactive");
            panic!("Token already verified or inactive");
        }
    }
    
    /// Processes a streaming payout/settlement for a liability
    /// Reduces remaining amount and releases proportional collateral
    pub fn stream_settlement(env: Env, token_id: u64, payout_amount: i128, settler: Address) {
        // Require settler authentication
        settler.require_auth();
        
        let mut ltoken = Self::view_token(env.clone(), token_id);
        
        if !ltoken.is_active {
            panic!("Token is not active");
        }
        
        if !ltoken.oracle_verified {
            panic!("Token must be oracle-verified before settlement");
        }
        
        if payout_amount > ltoken.remaining_amount {
            panic!("Payout exceeds remaining liability");
        }
        
        // Calculate proportional collateral release
        let collateral_release = (ltoken.collateral_locked * payout_amount) / ltoken.principal_amount;
        
        ltoken.remaining_amount -= payout_amount;
        ltoken.collateral_locked -= collateral_release;
        
        // If fully settled, mark as inactive
        if ltoken.remaining_amount == 0 {
            ltoken.is_active = false;
            
            let mut stats = Self::view_protocol_stats(env.clone());
            stats.active_tokens -= 1;
            env.storage().instance().set(&STATS, &stats);
        }
        
        env.storage().instance().set(&TokenBook::Token(token_id), &ltoken);
        env.storage().instance().extend_ttl(100000, 100000);
        
        log!(&env, "Settlement of {} processed for token {}", payout_amount, token_id);
    }
    
    /// Closes an expired or defaulted liability
    /// Releases or liquidates collateral based on remaining amount
    pub fn close_liability(env: Env, token_id: u64, closer: Address) {
        closer.require_auth();
        
        let mut ltoken = Self::view_token(env.clone(), token_id);
        
        if !ltoken.is_active {
            panic!("Token already closed");
        }
        
        let current_time = env.ledger().timestamp();
        
        // Allow closure if matured or if issuer wants to close
        if current_time >= ltoken.maturity_time || closer == ltoken.issuer {
            ltoken.is_active = false;
            
            let mut stats = Self::view_protocol_stats(env.clone());
            stats.active_tokens -= 1;
            env.storage().instance().set(&STATS, &stats);
            
            env.storage().instance().set(&TokenBook::Token(token_id), &ltoken);
            env.storage().instance().extend_ttl(100000, 100000);
            
            log!(&env, "L-Token {} closed", token_id);
        } else {
            panic!("Cannot close token before maturity");
        }
    }
    
    /// View function to retrieve L-Token details
    pub fn view_token(env: Env, token_id: u64) -> LToken {
        let key = TokenBook::Token(token_id);
        
        env.storage().instance().get(&key).unwrap_or(LToken {
            token_id: 0,
            issuer: Address::from_string(&String::from_str(&env, "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF")),
            liability_type: String::from_str(&env, "NONE"),
            principal_amount: 0,
            remaining_amount: 0,
            issue_time: 0,
            maturity_time: 0,
            is_active: false,
            collateral_locked: 0,
            oracle_verified: false,
        })
    }
    
    /// View function to retrieve protocol-wide statistics
    pub fn view_protocol_stats(env: Env) -> ProtocolStats {
        env.storage().instance().get(&STATS).unwrap_or(ProtocolStats {
            total_tokens: 0,
            active_tokens: 0,
            total_volume: 0,
            total_collateral: 0,
        })
    }
}