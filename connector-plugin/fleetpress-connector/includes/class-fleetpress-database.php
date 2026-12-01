<?php
/**
 * Database backup and restore without SSH.
 *
 * The export writes a gzipped SQL file into the private backups folder, one statement
 * per line. Both export and restore work in time-limited steps: each request does about
 * 20 seconds of work and returns a cursor, and the app keeps calling until it is done.
 * That keeps every request well inside the limits of shared hosting.
 *
 * A restore first loads everything into temporary tables. The live tables are replaced
 * in one atomic step at the very end, so the site (and this connection) keeps working
 * while a large restore is in progress, and a failed restore changes nothing.
 *
 * @package FleetPress_Connector
 */

defined( 'ABSPATH' ) || exit;

/**
 * Database export and import.
 */
class FleetPress_Database {

	/** Seconds of work per request. */
	const STEP_SECONDS = 20;
	const ROWS_PER_QUERY = 500;
	/** An INSERT statement is closed once it reaches about this many bytes. */
	const STATEMENT_BYTES = 524288;
	const TEMP_PREFIX = 'fpt_';

	/**
	 * The site's tables, without the connector's own tables, in a fixed order.
	 *
	 * @return string[]
	 */
	public static function tables() {
		global $wpdb;
		// phpcs:ignore WordPress.DB.DirectDatabaseQuery -- Listing tables.
		$tables = $wpdb->get_col( $wpdb->prepare( 'SHOW TABLES LIKE %s', $wpdb->esc_like( $wpdb->prefix ) . '%' ) );
		$tables = array_values( array_diff( (array) $tables, FleetPress_Store::table_names() ) );
		sort( $tables );
		return $tables;
	}

	/**
	 * Whether a table name is safe to put between backticks.
	 *
	 * @param mixed $table Table name.
	 * @return bool
	 */
	private static function is_table_name( $table ) {
		return is_string( $table ) && 1 === preg_match( '/^[A-Za-z0-9_$]{1,64}$/', $table );
	}

	/**
	 * Whether the site can make database backups: the folder is writable and gzip is available.
	 *
	 * @return bool
	 */
	public static function is_available() {
		$dir = FleetPress_Backups::dir();
		return ! is_wp_error( $dir ) && wp_is_writable( $dir ) && function_exists( 'gzopen' );
	}

	/**
	 * One value as SQL.
	 *
	 * @param mixed $value Column value.
	 * @return string
	 */
	private static function sql_value( $value ) {
		global $wpdb;
		if ( null === $value ) {
			return 'NULL';
		}
		// _real_escape() also escapes line breaks, which keeps one statement on one line.
		// phpcs:ignore WordPress.DB.DirectDatabaseQuery -- Escaping only.
		return "'" . $wpdb->remove_placeholder_escape( $wpdb->_real_escape( (string) $value ) ) . "'";
	}

	/**
	 * The primary key column names of a table, in key order.
	 *
	 * @param string $table Table name.
	 * @return string[]
	 */
	private static function primary_key( $table ) {
		global $wpdb;
		// phpcs:ignore WordPress.DB.DirectDatabaseQuery, WordPress.DB.PreparedSQL.InterpolatedNotPrepared -- Table name is checked.
		$keys    = $wpdb->get_results( "SHOW KEYS FROM `{$table}` WHERE Key_name = 'PRIMARY'", ARRAY_A );
		$columns = array();
		foreach ( (array) $keys as $key ) {
			$columns[ (int) $key['Seq_in_index'] ] = str_replace( '`', '', $key['Column_name'] );
		}
		ksort( $columns );
		return array_values( $columns );
	}

	/**
	 * The primary key columns of a table, for a stable row order between requests.
	 *
	 * @param string $table Table name.
	 * @return string ORDER BY clause, or empty.
	 */
	private static function order_by( $table ) {
		global $wpdb;
		// phpcs:ignore WordPress.DB.DirectDatabaseQuery, WordPress.DB.PreparedSQL.InterpolatedNotPrepared -- Table name is checked.
		$keys    = $wpdb->get_results( "SHOW KEYS FROM `{$table}` WHERE Key_name = 'PRIMARY'", ARRAY_A );
		$columns = array();
		foreach ( (array) $keys as $key ) {
			$columns[ (int) $key['Seq_in_index'] ] = '`' . str_replace( '`', '', $key['Column_name'] ) . '`';
		}
		ksort( $columns );
		return $columns ? ' ORDER BY ' . implode( ', ', $columns ) : '';
	}

	/**
	 * Does one step of an export.
	 *
	 * @param array|null $cursor Null to start; otherwise the cursor from the previous step.
	 * @return array|WP_Error array( done, cursor, backup? )
	 */
	public static function export_step( $cursor ) {
		global $wpdb;
		$failed = new WP_Error( 'fleetpress_backup_failed', __( 'The site could not back up its database, so nothing was changed.', 'fleetpress-connector' ), array( 'status' => 500 ) );
		$dir    = FleetPress_Backups::dir();
		if ( is_wp_error( $dir ) || ! self::is_available() ) {
			return $failed;
		}

		$fresh = ! is_array( $cursor );
		if ( $fresh ) {
			$cursor = array(
				'file'   => FleetPress_Backups::make_name( 'db', '', get_bloginfo( 'version' ) ),
				'table'  => 0,
				'offset' => 0,
				'after'  => null,
			);
		}
		$parts = FleetPress_Backups::parse_name( isset( $cursor['file'] ) ? $cursor['file'] : '' );
		if ( null === $parts || 'db' !== $parts['kind'] ) {
			return new WP_Error( 'fleetpress_invalid_cursor', __( 'The backup could not be continued.', 'fleetpress-connector' ), array( 'status' => 400 ) );
		}
		// Written under a hidden name and renamed when complete, so an export that never
		// finishes is never listed, restored, or taken as the backup before an update.
		$file   = $dir . '.partial-' . $cursor['file'];
		$table  = max( 0, (int) $cursor['table'] );
		$offset = max( 0, (int) $cursor['offset'] );
		// The last primary key written: rows are read after it, not by position, so a row
		// deleted between steps cannot make the next rows shift and be skipped.
		$after = isset( $cursor['after'] ) && is_array( $cursor['after'] ) ? array_values( array_map( 'strval', $cursor['after'] ) ) : null;
		if ( $fresh && is_file( $file ) ) {
			wp_delete_file( $file );
		}
		// A continued export must be continuing a file that is really there.
		if ( ( $table > 0 || $offset > 0 || null !== $after ) && ! is_file( $file ) ) {
			return new WP_Error( 'fleetpress_invalid_cursor', __( 'The backup could not be continued.', 'fleetpress-connector' ), array( 'status' => 400 ) );
		}

		// Appending writes a new gzip member each step; together they are one valid gzip file.
		// phpcs:ignore WordPress.WP.AlternativeFunctions.file_system_operations_fopen -- Streaming a large file.
		$out = gzopen( $file, 'ab6' );
		if ( ! $out ) {
			return $failed;
		}
		$tables   = self::tables();
		$deadline = microtime( true ) + self::STEP_SECONDS;

		while ( $table < count( $tables ) && microtime( true ) < $deadline ) {
			$name = $tables[ $table ];
			if ( ! self::is_table_name( $name ) ) {
				++$table;
				continue;
			}
			if ( 0 === $offset ) {
				// phpcs:ignore WordPress.DB.DirectDatabaseQuery, WordPress.DB.PreparedSQL.InterpolatedNotPrepared -- Table name is checked.
				$create = $wpdb->get_row( "SHOW CREATE TABLE `{$name}`", ARRAY_N );
				if ( empty( $create[1] ) ) {
					gzclose( $out );
					return $failed;
				}
				gzwrite( $out, "DROP TABLE IF EXISTS `{$name}`;\n" );
				gzwrite( $out, preg_replace( '/\s*\n\s*/', ' ', $create[1] ) . ";\n" );
			}
			$order      = self::order_by( $name );
			$key        = self::primary_key( $name );
			$table_done = false;
			while ( microtime( true ) < $deadline ) {
				if ( $key ) {
					$columns = '(`' . implode( '`,`', $key ) . '`)';
					$where   = null === $after ? '' : $wpdb->prepare( " WHERE {$columns} > (" . implode( ',', array_fill( 0, count( $key ), '%s' ) ) . ')', $after ); // phpcs:ignore WordPress.DB.PreparedSQL.InterpolatedNotPrepared -- Column names come from SHOW KEYS.
					// phpcs:ignore WordPress.DB.DirectDatabaseQuery, WordPress.DB.PreparedSQL.InterpolatedNotPrepared -- Table name is checked; values are prepared above.
					$rows = $wpdb->get_results( $wpdb->prepare( "SELECT * FROM `{$name}`{$where}{$order} LIMIT %d", self::ROWS_PER_QUERY ), ARRAY_A );
				} else {
					// No primary key: no stable order to continue from, so read by position.
					// phpcs:ignore WordPress.DB.DirectDatabaseQuery, WordPress.DB.PreparedSQL.InterpolatedNotPrepared -- Table name is checked.
					$rows = $wpdb->get_results( $wpdb->prepare( "SELECT * FROM `{$name}` LIMIT %d OFFSET %d", self::ROWS_PER_QUERY, $offset ), ARRAY_A );
				}
				if ( empty( $rows ) ) {
					$table_done = true;
					break;
				}
				$statement = '';
				foreach ( $rows as $row ) {
					$statement .= ( '' === $statement ? "INSERT INTO `{$name}` VALUES " : ',' ) . '(' . implode( ',', array_map( array( __CLASS__, 'sql_value' ), $row ) ) . ')';
					if ( strlen( $statement ) >= self::STATEMENT_BYTES ) {
						gzwrite( $out, $statement . ";\n" );
						$statement = '';
					}
				}
				if ( '' !== $statement ) {
					gzwrite( $out, $statement . ";\n" );
				}
				$offset += count( $rows );
				if ( $key ) {
					$last  = end( $rows );
					$after = array();
					foreach ( $key as $column ) {
						$after[] = (string) $last[ $column ];
					}
				}
				if ( count( $rows ) < self::ROWS_PER_QUERY ) {
					$table_done = true;
					break;
				}
			}
			if ( $table_done ) {
				// This table is finished. Otherwise time ran out and the next step carries on from $offset.
				++$table;
				$offset = 0;
				$after  = null;
			}
		}
		gzclose( $out );

		if ( $table < count( $tables ) ) {
			return array(
				'done'   => false,
				'cursor' => array(
					'file'   => $cursor['file'],
					'table'  => $table,
					'offset' => $offset,
					'after'  => $after,
				),
			);
		}
		// Complete: give it its real name.
		if ( ! rename( $file, $dir . $cursor['file'] ) ) { // phpcs:ignore WordPress.WP.AlternativeFunctions.rename_rename -- Same folder, atomic rename.
			return $failed;
		}
		FleetPress_Backups::prune( 'db', '' );
		return array(
			'done'   => true,
			'cursor' => null,
			'backup' => FleetPress_Backups::describe( $cursor['file'] ),
		);
	}

	/**
	 * The temporary table a table is loaded into during a restore.
	 *
	 * @param string $table Live table name.
	 * @return string
	 */
	private static function temp_name( $table ) {
		return self::TEMP_PREFIX . substr( md5( $table ), 0, 20 );
	}

	/**
	 * Does one step of a restore.
	 *
	 * @param mixed      $backup_id Backup file name.
	 * @param array|null $cursor    Null to start; otherwise the cursor from the previous step.
	 * @return array|WP_Error array( done, cursor )
	 */
	public static function import_step( $backup_id, $cursor ) {
		global $wpdb;
		$path = FleetPress_Backups::path( $backup_id );
		if ( is_wp_error( $path ) ) {
			return $path;
		}
		$parts = FleetPress_Backups::parse_name( $backup_id );
		if ( 'db' !== $parts['kind'] ) {
			return new WP_Error( 'fleetpress_invalid_kind', __( 'That backup is not a database backup.', 'fleetpress-connector' ), array( 'status' => 400 ) );
		}
		$failed = static function ( $detail ) use ( &$tables ) {
			// Nothing live was touched: just remove the temporary tables.
			FleetPress_Database::drop_temp_tables( (array) $tables );
			return new WP_Error(
				'fleetpress_restore_failed',
				__( 'The site could not restore its database. Nothing was changed.', 'fleetpress-connector' ),
				array(
					'status' => 500,
					'detail' => (string) $detail,
				)
			);
		};

		$position = is_array( $cursor ) && isset( $cursor['position'] ) ? max( 0, (int) $cursor['position'] ) : 0;
		$tables   = is_array( $cursor ) && isset( $cursor['tables'] ) && is_array( $cursor['tables'] ) ? array_values( array_filter( $cursor['tables'], array( __CLASS__, 'is_table_name' ) ) ) : array();
		if ( 0 === $position ) {
			$tables = array();
		}

		// phpcs:ignore WordPress.WP.AlternativeFunctions.file_system_operations_fopen -- Streaming a large file.
		$in = gzopen( $path, 'rb' );
		if ( ! $in || ( $position > 0 && -1 === gzseek( $in, $position ) ) ) {
			return $failed( 'could not open the backup file' );
		}
		$deadline = microtime( true ) + self::STEP_SECONDS;
		$suppress = $wpdb->suppress_errors( true );

		while ( ! gzeof( $in ) && microtime( true ) < $deadline ) {
			$line = gzgets( $in );
			if ( false === $line ) {
				break;
			}
			$statement = rtrim( $line, "\r\n" );
			if ( '' === $statement ) {
				continue;
			}
			// Every statement starts with one of three fixed forms naming one table.
			if ( 1 !== preg_match( '/^(DROP TABLE IF EXISTS|CREATE TABLE|INSERT INTO) `([A-Za-z0-9_$]{1,64})`/', $statement, $m ) ) {
				$wpdb->suppress_errors( $suppress );
				gzclose( $in );
				return $failed( 'the backup file has a line FleetPress did not write' );
			}
			$temp = self::temp_name( $m[2] );
			if ( ! in_array( $m[2], $tables, true ) ) {
				$tables[] = $m[2];
			}
			$rewritten = $m[1] . ' `' . $temp . '`' . substr( $statement, strlen( $m[0] ) );
			// phpcs:ignore WordPress.DB.DirectDatabaseQuery, WordPress.DB.PreparedSQL.NotPrepared -- Replaying a dump this plugin wrote, into temporary tables.
			if ( false === $wpdb->query( $rewritten ) ) {
				$error = $wpdb->last_error;
				$wpdb->suppress_errors( $suppress );
				gzclose( $in );
				return $failed( $error );
			}
		}
		$finished = gzeof( $in );
		$position = gztell( $in );
		gzclose( $in );

		if ( ! $finished ) {
			$wpdb->suppress_errors( $suppress );
			return array(
				'done'   => false,
				'cursor' => array(
					'position' => $position,
					'tables'   => $tables,
				),
			);
		}
		if ( empty( $tables ) ) {
			$wpdb->suppress_errors( $suppress );
			return $failed( 'the backup file is empty' );
		}

		// Keep this connection alive across the restore: carry the connector's own options
		// (paired apps, backup folder) from the live options table into the restored one.
		if ( in_array( $wpdb->options, $tables, true ) ) {
			$temp_options = self::temp_name( $wpdb->options );
			$like         = $wpdb->esc_like( 'fleetpress_connector_' ) . '%';
			// phpcs:disable WordPress.DB.DirectDatabaseQuery, WordPress.DB.PreparedSQL.InterpolatedNotPrepared -- Table names are checked.
			$wpdb->query( $wpdb->prepare( "DELETE FROM `{$temp_options}` WHERE option_name LIKE %s", $like ) );
			$wpdb->query( $wpdb->prepare( "INSERT INTO `{$temp_options}` (option_name, option_value, autoload) SELECT option_name, option_value, autoload FROM `{$wpdb->options}` WHERE option_name LIKE %s", $like ) );
			// phpcs:enable
		}

		// One atomic statement swaps every table.
		$renames = array();
		$old     = array();
		foreach ( $tables as $table ) {
			$aside = self::TEMP_PREFIX . 'old_' . substr( md5( $table ), 0, 16 );
			// phpcs:ignore WordPress.DB.DirectDatabaseQuery, WordPress.DB.PreparedSQL.InterpolatedNotPrepared -- Table names are checked.
			$exists = $wpdb->get_var( $wpdb->prepare( 'SHOW TABLES LIKE %s', $wpdb->esc_like( $table ) ) );
			if ( $exists ) {
				$renames[] = "`{$table}` TO `{$aside}`";
				$old[]     = $aside;
			}
			$renames[] = '`' . self::temp_name( $table ) . "` TO `{$table}`";
		}
		// phpcs:ignore WordPress.DB.DirectDatabaseQuery, WordPress.DB.PreparedSQL.NotPrepared -- Table names are checked.
		$swapped = $wpdb->query( 'RENAME TABLE ' . implode( ', ', $renames ) );
		if ( false === $swapped ) {
			$error = $wpdb->last_error;
			$wpdb->suppress_errors( $suppress );
			return $failed( $error );
		}
		foreach ( $old as $aside ) {
			// phpcs:ignore WordPress.DB.DirectDatabaseQuery, WordPress.DB.PreparedSQL.InterpolatedNotPrepared -- Table names are built above.
			$wpdb->query( "DROP TABLE IF EXISTS `{$aside}`" );
		}
		$wpdb->suppress_errors( $suppress );
		wp_cache_flush();
		return array(
			'done'   => true,
			'cursor' => null,
		);
	}

	/**
	 * Removes the temporary tables of a restore that did not finish.
	 *
	 * @param string[] $tables Live table names the restore was loading.
	 */
	public static function drop_temp_tables( array $tables ) {
		global $wpdb;
		foreach ( $tables as $table ) {
			if ( self::is_table_name( $table ) ) {
				$temp = self::temp_name( $table );
				// phpcs:ignore WordPress.DB.DirectDatabaseQuery, WordPress.DB.PreparedSQL.InterpolatedNotPrepared -- Table name is built from a checked name.
				$wpdb->query( "DROP TABLE IF EXISTS `{$temp}`" );
			}
		}
	}
}
