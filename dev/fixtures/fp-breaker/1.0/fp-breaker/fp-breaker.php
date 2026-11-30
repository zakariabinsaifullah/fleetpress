<?php
/**
 * Plugin Name: FP Breaker
 * Description: FleetPress test fixture. Version 1.0 works. Version 2.0 breaks the site on purpose.
 * Version:     1.0.0
 * Author:      FleetPress
 * License:     GPL-2.0-or-later
 * Update URI:  https://fleetpress.test/fp-breaker
 *
 * @package FP_Breaker
 */

defined( 'ABSPATH' ) || exit;

/**
 * Prints a marker so tests can see that this version is running.
 */
function fp_breaker_marker() {
	echo "\n<!-- fp-breaker 1.0.0 OK -->\n";
}
add_action( 'wp_footer', 'fp_breaker_marker' );
