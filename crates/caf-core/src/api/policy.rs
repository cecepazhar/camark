//! Command policy classification and registry.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Policy {
    /// Works while vault is locked (setup, initial unlock, status, app info).
    Public,
    /// Vault must be unlocked, but no profile session required.
    Unlocked,
    /// Vault must be unlocked and an active profile session must exist.
    Session,
    /// Specific RBAC permission required on the active profile session.
    Requires(&'static str),
}

/// Metadata describing a registered command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandPolicy {
    pub name: &'static str,
    pub policy: Policy,
    pub returns_list: bool,
}

pub const COMMAND_POLICIES: &[CommandPolicy] = &[
    // Build edition (Public)
    CommandPolicy {
        name: "app_edition",
        policy: Policy::Public,
        returns_list: false,
    },
    // Window management (Public)
    CommandPolicy {
        name: "window_minimize",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "window_maximize",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "window_close",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "window_show",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "window_start_dragging",
        policy: Policy::Public,
        returns_list: false,
    },
    // Vault commands
    CommandPolicy {
        name: "is_vault_initialized",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "validate_vault_password",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "lock_vault",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "change_master_password",
        policy: Policy::Requires("security:manage"),
        returns_list: false,
    },
    CommandPolicy {
        name: "reset_vault",
        policy: Policy::Requires("security:manage"),
        returns_list: false,
    },
    // Profiles
    CommandPolicy {
        name: "list_profiles",
        policy: Policy::Unlocked,
        returns_list: true,
    },
    CommandPolicy {
        name: "save_profile",
        policy: Policy::Session,
        returns_list: false,
    },
    CommandPolicy {
        name: "verify_pin",
        policy: Policy::Unlocked,
        returns_list: false,
    },
    // Notes
    CommandPolicy {
        name: "list_notes",
        policy: Policy::Session,
        returns_list: true,
    },
    CommandPolicy {
        name: "save_note",
        policy: Policy::Session,
        returns_list: false,
    },
    CommandPolicy {
        name: "delete_note",
        policy: Policy::Session,
        returns_list: false,
    },
    // AI
    CommandPolicy {
        name: "get_ai_settings",
        policy: Policy::Session,
        returns_list: false,
    },
    CommandPolicy {
        name: "save_ai_settings",
        policy: Policy::Requires("settings:manage"),
        returns_list: false,
    },
    CommandPolicy {
        name: "test_ai_connection",
        policy: Policy::Requires("ai:manage"),
        returns_list: false,
    },
    CommandPolicy {
        name: "set_ai_api_key",
        policy: Policy::Requires("ai:manage"),
        returns_list: false,
    },
    CommandPolicy {
        name: "clear_ai_api_key",
        policy: Policy::Requires("ai:manage"),
        returns_list: false,
    },
    CommandPolicy {
        name: "ai_preview_context",
        policy: Policy::Session,
        returns_list: false,
    },
    CommandPolicy {
        name: "ai_chat",
        policy: Policy::Session,
        returns_list: false,
    },
    // Feedback & Crash
    CommandPolicy {
        name: "submit_feedback",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "get_pending_crash_report",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "submit_crash_report",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "dismiss_crash_report",
        policy: Policy::Public,
        returns_list: false,
    },
    // Backup
    CommandPolicy {
        name: "export_encrypted_backup",
        policy: Policy::Requires("backup:export"),
        returns_list: false,
    },
    CommandPolicy {
        name: "import_encrypted_backup",
        policy: Policy::Requires("backup:import"),
        returns_list: false,
    },
    // Preferences
    CommandPolicy {
        name: "get_performance_prefs",
        policy: Policy::Session,
        returns_list: false,
    },
    CommandPolicy {
        name: "set_performance_prefs",
        policy: Policy::Session,
        returns_list: false,
    },
    CommandPolicy {
        name: "performance_memory_usage",
        policy: Policy::Session,
        returns_list: false,
    },
    CommandPolicy {
        name: "performance_clear_cache",
        policy: Policy::Session,
        returns_list: false,
    },
    // CAMark Workspace
    CommandPolicy {
        name: "workspace_list_directory",
        policy: Policy::Public,
        returns_list: true,
    },
    CommandPolicy {
        name: "workspace_read_file",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "workspace_read_file_base64",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "workspace_write_file",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "workspace_create_file",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "workspace_create_directory",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "workspace_rename_file",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "workspace_delete_file",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "workspace_reveal_file",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "workspace_copy_file",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "workspace_open_file_app",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "workspace_save_image",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "workspace_move_note_assets",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "get_initial_file_path",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "workspace_search",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "workspace_watch_directory",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "workspace_unwatch_directory",
        policy: Policy::Public,
        returns_list: false,
    },
    // CAMark Encrypted Vault Documents
    CommandPolicy {
        name: "vault_list_documents",
        policy: Policy::Session,
        returns_list: true,
    },
    CommandPolicy {
        name: "vault_save_document",
        policy: Policy::Session,
        returns_list: false,
    },
    CommandPolicy {
        name: "vault_delete_document",
        policy: Policy::Session,
        returns_list: false,
    },
    // CAMark Standalone HTML Exporter
    CommandPolicy {
        name: "export_document_html",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "export_document_pdf",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "ai_copilot_action",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "pro_status",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "verify_pro_feature",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "pro_server_available",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "pro_login",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "pro_register",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "pro_activate_license",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "pro_logout",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "splash_ready",
        policy: Policy::Public,
        returns_list: false,
    },
    CommandPolicy {
        name: "splash_step",
        policy: Policy::Public,
        returns_list: false,
    },
];

pub fn get_command_policy(command_name: &str) -> Option<&'static CommandPolicy> {
    COMMAND_POLICIES.iter().find(|cp| cp.name == command_name)
}
