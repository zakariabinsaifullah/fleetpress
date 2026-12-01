<?php
/**
 * Plugin Name: FP Load Fatal
 * Description: FleetPress test fixture. Version 1.0 works. Version 2.0 fails the moment WordPress loads it.
 * Version:     2.0.0
 * Author:      FleetPress
 * License:     GPL-2.0-or-later
 * Update URI:  https://fleetpress.test/fp-loadfatal
 *
 * @package FP_Load_Fatal
 */

defined( 'ABSPATH' ) || exit;

// Fails while the file itself is being loaded, before any hook runs. Unlike FP Breaker,
// this also kills the request that switches the plugin back on after an update.
fp_loadfatal_this_function_does_not_exist();
