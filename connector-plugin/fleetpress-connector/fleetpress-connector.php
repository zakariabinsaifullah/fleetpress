<?php
/**
 * Plugin Name:       FleetPress Connector
 * Plugin URI:        https://github.com/zakariabinsaifullah/fleetpress
 * Description:       Lets the FleetPress desktop app update and look after this site over a signed, secure connection. No SSH needed.
 * Version:           0.2.0
 * Requires at least: 6.3
 * Requires PHP:      7.4
 * Author:            FleetPress
 * License:           GPL-2.0-or-later
 * License URI:       https://www.gnu.org/licenses/gpl-2.0.html
 * Text Domain:       fleetpress-connector
 * Domain Path:       /languages
 *
 * @package FleetPress_Connector
 */

defined( 'ABSPATH' ) || exit;

define( 'FLEETPRESS_CONNECTOR_VERSION', '0.2.0' );
define( 'FLEETPRESS_CONNECTOR_FILE', __FILE__ );
define( 'FLEETPRESS_CONNECTOR_DIR', plugin_dir_path( __FILE__ ) );
define( 'FLEETPRESS_CONNECTOR_MIN_PHP', '7.4' );
define( 'FLEETPRESS_CONNECTOR_MIN_WP', '6.3' );

/**
 * Says why this site cannot run the connector, or returns an empty string if it can.
 *
 * @return string
 */
function fleetpress_connector_blocker() {
	if ( version_compare( PHP_VERSION, FLEETPRESS_CONNECTOR_MIN_PHP, '<' ) ) {
		/* translators: 1: required PHP version, 2: current PHP version. */
		return sprintf( __( 'FleetPress Connector needs PHP %1$s or newer. This site runs PHP %2$s.', 'fleetpress-connector' ), FLEETPRESS_CONNECTOR_MIN_PHP, PHP_VERSION );
	}
	if ( version_compare( get_bloginfo( 'version' ), FLEETPRESS_CONNECTOR_MIN_WP, '<' ) ) {
		/* translators: 1: required WordPress version, 2: current WordPress version. */
		return sprintf( __( 'FleetPress Connector needs WordPress %1$s or newer. This site runs WordPress %2$s.', 'fleetpress-connector' ), FLEETPRESS_CONNECTOR_MIN_WP, get_bloginfo( 'version' ) );
	}
	if ( is_multisite() ) {
		return __( 'FleetPress Connector does not support WordPress multisite networks yet.', 'fleetpress-connector' );
	}
	if ( ! function_exists( 'sodium_crypto_sign_verify_detached' ) ) {
		return __( 'FleetPress Connector needs the sodium functions that come with WordPress, and they are not available on this site.', 'fleetpress-connector' );
	}
	return '';
}

/**
 * Refuses to activate on a site that cannot run the connector.
 */
function fleetpress_connector_activate() {
	$blocker = fleetpress_connector_blocker();
	if ( '' !== $blocker ) {
		deactivate_plugins( plugin_basename( FLEETPRESS_CONNECTOR_FILE ) );
		wp_die( esc_html( $blocker ), esc_html__( 'FleetPress Connector', 'fleetpress-connector' ), array( 'back_link' => true ) );
	}
	fleetpress_connector_load();
	FleetPress_Store::install();
	FleetPress_Rescue::install();
}
register_activation_hook( __FILE__, 'fleetpress_connector_activate' );

/**
 * Deactivating keeps paired apps and backups, so the plugin can be switched back on.
 * The rescue helper is removed, because it only works together with this plugin.
 */
function fleetpress_connector_deactivate() {
	fleetpress_connector_load();
	FleetPress_Rescue::uninstall();
}
register_deactivation_hook( __FILE__, 'fleetpress_connector_deactivate' );

/**
 * Loads the plugin's classes.
 */
function fleetpress_connector_load() {
	$classes = array( 'store', 'log', 'auth', 'pairing', 'operations', 'backups', 'database', 'updater', 'cache', 'rescue', 'files', 'routes', 'admin' );
	foreach ( $classes as $class ) {
		require_once FLEETPRESS_CONNECTOR_DIR . 'includes/class-fleetpress-' . $class . '.php';
	}
}

/**
 * Starts the plugin, or shows why it cannot start.
 */
function fleetpress_connector_boot() {
	load_plugin_textdomain( 'fleetpress-connector', false, dirname( plugin_basename( FLEETPRESS_CONNECTOR_FILE ) ) . '/languages' );

	$blocker = fleetpress_connector_blocker();
	if ( '' !== $blocker ) {
		add_action(
			'admin_notices',
			static function () use ( $blocker ) {
				if ( current_user_can( 'activate_plugins' ) ) {
					printf( '<div class="notice notice-error"><p>%s</p></div>', esc_html( $blocker ) );
				}
			}
		);
		return;
	}

	fleetpress_connector_load();
	FleetPress_Store::maybe_upgrade();
	FleetPress_Routes::init();
	FleetPress_Admin::init();
	FleetPress_Rescue::init();
}
add_action( 'plugins_loaded', 'fleetpress_connector_boot' );
