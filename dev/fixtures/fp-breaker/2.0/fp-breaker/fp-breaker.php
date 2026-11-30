<?php
/**
 * Plugin Name: FP Breaker
 * Description: FleetPress test fixture. Version 1.0 works. Version 2.0 breaks the site on purpose.
 * Version:     2.0.0
 * Author:      FleetPress
 * License:     GPL-2.0-or-later
 * Update URI:  https://fleetpress.test/fp-breaker
 *
 * @package FP_Breaker
 */

defined( 'ABSPATH' ) || exit;

/**
 * Breaks every request outside wp-admin and the login page: the front end, the REST API
 * and WP-CLI. This is what a bad plugin update looks like, and it is why FleetPress
 * needs `--skip-plugins` (SSH mode) and the rescue mu-plugin (plugin mode).
 */
function fp_breaker_break_site() {
	if ( is_admin() || 'wp-login.php' === ( $GLOBALS['pagenow'] ?? '' ) ) {
		return;
	}
	fp_breaker_this_function_does_not_exist();
}
add_action( 'init', 'fp_breaker_break_site' );
