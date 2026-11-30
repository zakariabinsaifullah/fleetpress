<?php
/**
 * Removes everything the connector stored: its tables, options, backups and the rescue helper.
 *
 * @package FleetPress_Connector
 */

defined( 'WP_UNINSTALL_PLUGIN' ) || exit;

$fleetpress_dir = plugin_dir_path( __FILE__ );
foreach ( array( 'store', 'log', 'auth', 'backups', 'rescue' ) as $fleetpress_class ) {
	require_once $fleetpress_dir . 'includes/class-fleetpress-' . $fleetpress_class . '.php';
}

FleetPress_Rescue::uninstall();
FleetPress_Backups::delete_everything();
FleetPress_Store::uninstall();
