<?php
/**
 * What the connector keeps in the database: its two tables and its options.
 *
 * @package FleetPress_Connector
 */

defined( 'ABSPATH' ) || exit;

/**
 * Tables and options.
 */
class FleetPress_Store {

	const SCHEMA_VERSION = 1;

	const OPTION_SCHEMA      = 'fleetpress_connector_schema';
	const OPTION_SITE_ID     = 'fleetpress_connector_site_id';
	const OPTION_KEYS        = 'fleetpress_connector_keys';
	const OPTION_PAIRING     = 'fleetpress_connector_pairing';
	const OPTION_LOG         = 'fleetpress_connector_log';
	const OPTION_BACKUP_DIR  = 'fleetpress_connector_backup_dir';
	const OPTION_FILE_ACCESS = 'fleetpress_connector_file_access';
	const OPTION_LOOPBACK    = 'fleetpress_connector_loopback';
	const OPTION_LAST_USED   = 'fleetpress_connector_last_used';

	/**
	 * Every option this plugin owns. Used on uninstall, and to carry them across a database restore.
	 *
	 * @return string[]
	 */
	public static function option_names() {
		return array(
			self::OPTION_SCHEMA,
			self::OPTION_SITE_ID,
			self::OPTION_KEYS,
			self::OPTION_PAIRING,
			self::OPTION_LOG,
			self::OPTION_BACKUP_DIR,
			self::OPTION_FILE_ACCESS,
			self::OPTION_LOOPBACK,
			self::OPTION_LAST_USED,
		);
	}

	/**
	 * Used request nonces, kept until they expire, so a request cannot be replayed.
	 * A table (not transients) because an object cache may drop transients early.
	 *
	 * @return string
	 */
	public static function nonces_table() {
		global $wpdb;
		return $wpdb->prefix . 'fleetpress_nonces';
	}

	/**
	 * State and result of each changing request, so the app can ask what happened after a dropped connection.
	 *
	 * @return string
	 */
	public static function operations_table() {
		global $wpdb;
		return $wpdb->prefix . 'fleetpress_operations';
	}

	/**
	 * The connector's own tables. They are left out of database backups and restores.
	 *
	 * @return string[]
	 */
	public static function table_names() {
		return array( self::nonces_table(), self::operations_table() );
	}

	/**
	 * Creates the tables and the site ID.
	 */
	public static function install() {
		global $wpdb;
		require_once ABSPATH . 'wp-admin/includes/upgrade.php';
		$charset = $wpdb->get_charset_collate();

		dbDelta(
			'CREATE TABLE ' . self::nonces_table() . " (
				nonce varchar(64) NOT NULL,
				expires bigint(20) unsigned NOT NULL,
				PRIMARY KEY  (nonce),
				KEY expires (expires)
			) {$charset};"
		);
		dbDelta(
			'CREATE TABLE ' . self::operations_table() . " (
				id varchar(64) NOT NULL,
				kind varchar(40) NOT NULL,
				state varchar(20) NOT NULL,
				result longtext NULL,
				started bigint(20) unsigned NOT NULL,
				finished bigint(20) unsigned NULL,
				PRIMARY KEY  (id),
				KEY started (started)
			) {$charset};"
		);

		if ( ! get_option( self::OPTION_SITE_ID ) ) {
			add_option( self::OPTION_SITE_ID, wp_generate_uuid4(), '', false );
		}
		update_option( self::OPTION_SCHEMA, self::SCHEMA_VERSION, false );
	}

	/**
	 * Creates or updates the tables after the plugin files were replaced by a newer version.
	 */
	public static function maybe_upgrade() {
		if ( (int) get_option( self::OPTION_SCHEMA ) !== self::SCHEMA_VERSION ) {
			self::install();
		}
	}

	/**
	 * Drops the tables and deletes the options.
	 */
	public static function uninstall() {
		global $wpdb;
		foreach ( self::table_names() as $table ) {
			// phpcs:ignore WordPress.DB.DirectDatabaseQuery, WordPress.DB.PreparedSQL.InterpolatedNotPrepared -- Table names are built from the prefix and cannot be placeholders.
			$wpdb->query( "DROP TABLE IF EXISTS `{$table}`" );
		}
		foreach ( self::option_names() as $option ) {
			delete_option( $option );
		}
	}

	/**
	 * This site's ID, shown to the app when it pairs.
	 *
	 * @return string
	 */
	public static function site_id() {
		return (string) get_option( self::OPTION_SITE_ID, '' );
	}

	/**
	 * The paired apps: key ID => array( public_key, label, user_id, created, last_used ).
	 *
	 * @return array<string, array>
	 */
	public static function keys() {
		$keys = get_option( self::OPTION_KEYS, array() );
		if ( ! is_array( $keys ) ) {
			return array();
		}
		// "Last used" is kept apart, so recording it never rewrites the list of keys (and
		// so can never bring back a key that was just disconnected).
		$used = self::last_used();
		foreach ( $keys as $id => $key ) {
			if ( isset( $used[ $id ] ) ) {
				$keys[ $id ]['last_used'] = max( (int) ( isset( $key['last_used'] ) ? $key['last_used'] : 0 ), (int) $used[ $id ] );
			}
		}
		return $keys;
	}

	/**
	 * When each paired app was last used: key ID => timestamp.
	 *
	 * @return array<string, int>
	 */
	public static function last_used() {
		$used = get_option( self::OPTION_LAST_USED, array() );
		return is_array( $used ) ? $used : array();
	}

	/**
	 * Records that a paired app was used now.
	 *
	 * @param string $key_id Key ID.
	 */
	public static function mark_used( $key_id ) {
		$used            = self::last_used();
		$used[ $key_id ] = time();
		update_option( self::OPTION_LAST_USED, $used, false );
	}

	/**
	 * Saves the paired apps.
	 *
	 * @param array<string, array> $keys Paired apps.
	 */
	public static function save_keys( array $keys ) {
		update_option( self::OPTION_KEYS, $keys, false );
	}
}
