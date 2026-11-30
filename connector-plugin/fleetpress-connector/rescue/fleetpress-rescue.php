<?php
/**
 * Plugin Name: FleetPress Rescue
 * Description: Lets the FleetPress app switch off a broken plugin or put a backup back when the site shows a fatal error. Installed by the FleetPress Connector plugin.
 * Version:     0.0.0-template
 * Author:      FleetPress
 * License:     GPL-2.0-or-later
 *
 * Must-use plugins load before normal plugins, so this still runs when a normal plugin
 * breaks the site. It does nothing at all unless the request is a signed rescue request.
 *
 * @package FleetPress_Connector
 */

defined( 'ABSPATH' ) || exit;

// phpcs:ignore WordPress.Security.NonceVerification.Recommended -- Not a form: the request is authenticated by its Ed25519 signature.
if ( isset( $_GET['fleetpress_rescue'] ) && '1' === $_GET['fleetpress_rescue'] ) {
	// The connector fills in its own folder when it installs this file.
	$fleetpress_rescue_dir     = '__FLEETPRESS_CONNECTOR_DIR__';
	$fleetpress_rescue_handler = $fleetpress_rescue_dir . 'includes/class-fleetpress-rescue-handler.php';
	if ( is_readable( $fleetpress_rescue_handler ) ) {
		define( 'FLEETPRESS_RESCUE_CONNECTOR_DIR', $fleetpress_rescue_dir );
		require_once $fleetpress_rescue_handler;
		FleetPress_Rescue_Handler::handle();
	}
	unset( $fleetpress_rescue_dir, $fleetpress_rescue_handler );
}
