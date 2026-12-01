<?php
/**
 * Backups of plugin, theme and language folders, kept on the site itself.
 *
 * They live in `wp-content/fleetpress-backups/<random folder>/`. The random folder name
 * is what keeps them private on servers that ignore `.htaccess` (nginx); on Apache the
 * `.htaccess` file denies access as well.
 *
 * A backup is identified by its file name only, and the name must be one this class
 * created. A path is never accepted from outside.
 *
 * This class is also used by the rescue helper, before WordPress has fully loaded, so
 * it uses plain PHP file functions only.
 *
 * @package FleetPress_Connector
 */

defined( 'ABSPATH' ) || exit;

/**
 * Folder backups.
 */
class FleetPress_Backups {

	const KEEP       = 5;
	const NAME_REGEX = '/^(plugin|theme|languages|db)@([a-z0-9._-]+)@([A-Za-z0-9._+-]+)@([0-9]{8}T[0-9]{9}Z)\.(zip|sql\.gz)$/';

	/**
	 * Whether a string is a safe plugin or theme slug: `^[a-z0-9._-]+$`, and not a dot folder.
	 *
	 * @param mixed $slug Candidate slug.
	 * @return bool
	 */
	public static function is_slug( $slug ) {
		// No leading "-": WP-CLI and similar tools would read it as an option.
		return is_string( $slug ) && 1 === preg_match( '/^[a-z0-9._][a-z0-9._-]{0,199}$/', $slug ) && '.' !== $slug && '..' !== $slug;
	}

	/**
	 * The private folder backups are kept in, created on first use.
	 *
	 * @return string|WP_Error Path with a trailing slash.
	 */
	public static function dir() {
		$base   = WP_CONTENT_DIR . '/fleetpress-backups';
		$folder = get_option( FleetPress_Store::OPTION_BACKUP_DIR );
		if ( ! is_string( $folder ) || 1 !== preg_match( '/^[a-f0-9]{32}$/', $folder ) ) {
			$folder = bin2hex( random_bytes( 16 ) );
			update_option( FleetPress_Store::OPTION_BACKUP_DIR, $folder, false );
		}
		$dir = $base . '/' . $folder;
		if ( ! is_dir( $dir ) && ! wp_mkdir_p( $dir ) ) {
			return new WP_Error( 'fleetpress_backup_failed', __( 'The site could not create a folder for backups.', 'fleetpress-connector' ), array( 'status' => 500 ) );
		}
		foreach ( array( $base, $dir ) as $protect ) {
			if ( ! file_exists( $protect . '/index.php' ) ) {
				// phpcs:disable WordPress.WP.AlternativeFunctions.file_system_operations_file_put_contents -- Runs before WP_Filesystem is available (rescue).
				file_put_contents( $protect . '/index.php', "<?php\n// Silence is golden.\n" );
				file_put_contents( $protect . '/.htaccess', "Require all denied\nDeny from all\n" );
				// phpcs:enable
			}
		}
		return trailingslashit( $dir );
	}

	/**
	 * Splits a backup file name into its parts, or returns null if this class did not create it.
	 *
	 * @param mixed $name File name.
	 * @return array{kind: string, target: string, version: string|null}|null
	 */
	public static function parse_name( $name ) {
		if ( ! is_string( $name ) || 1 !== preg_match( self::NAME_REGEX, $name, $m ) ) {
			return null;
		}
		$is_db = ( 'db' === $m[1] );
		if ( $is_db !== ( 'sql.gz' === $m[5] ) ) {
			return null;
		}
		$needs_slug = in_array( $m[1], array( 'plugin', 'theme' ), true );
		if ( $needs_slug ? ! self::is_slug( $m[2] ) : '-' !== $m[2] ) {
			return null;
		}
		return array(
			'kind'    => $m[1],
			'target'  => $needs_slug ? $m[2] : '',
			'version' => ( '-' === $m[3] ) ? null : $m[3],
		);
	}

	/**
	 * Builds a backup file name.
	 *
	 * @param string      $kind    plugin, theme, languages or db.
	 * @param string      $target  Slug, or empty.
	 * @param string|null $version Version, if known.
	 * @return string
	 */
	public static function make_name( $kind, $target, $version ) {
		$version = ( null === $version || '' === $version ) ? '-' : preg_replace( '/[^A-Za-z0-9._+-]/', '_', $version );
		$stamp   = gmdate( 'Ymd\THis' ) . sprintf( '%03d', (int) ( ( microtime( true ) - floor( microtime( true ) ) ) * 1000 ) ) . 'Z';
		return sprintf( '%s@%s@%s@%s.%s', $kind, ( '' === $target ) ? '-' : $target, $version, $stamp, ( 'db' === $kind ) ? 'sql.gz' : 'zip' );
	}

	/**
	 * The full path of a backup, after checking the name and that the file exists.
	 *
	 * @param mixed $backup_id Backup file name.
	 * @return string|WP_Error
	 */
	public static function path( $backup_id ) {
		$dir = self::dir();
		if ( is_wp_error( $dir ) ) {
			return $dir;
		}
		if ( null === self::parse_name( $backup_id ) || ! is_file( $dir . $backup_id ) ) {
			return new WP_Error( 'fleetpress_backup_not_found', __( 'That backup does not exist on this site.', 'fleetpress-connector' ), array( 'status' => 404 ) );
		}
		return $dir . $backup_id;
	}

	/**
	 * Describes a backup for the app.
	 *
	 * @param string $name File name.
	 * @return array
	 */
	public static function describe( $name ) {
		$parts = self::parse_name( $name );
		$dir   = self::dir();
		$size  = ( ! is_wp_error( $dir ) && is_file( $dir . $name ) ) ? filesize( $dir . $name ) : null;
		return array(
			'kind'     => $parts['kind'],
			'target'   => $parts['target'],
			'version'  => $parts['version'],
			'location' => $name,
			'size'     => ( false === $size ) ? null : $size,
		);
	}

	/**
	 * Where a plugin, theme or the languages live: array( parent folder, name, is a single file ).
	 *
	 * @param string $kind plugin, theme or languages.
	 * @param string $slug Slug for plugins and themes.
	 * @return array{0: string, 1: string, 2: bool}|WP_Error
	 */
	public static function locate( $kind, $slug ) {
		if ( 'languages' === $kind ) {
			return array( dirname( WP_LANG_DIR ), basename( WP_LANG_DIR ), false );
		}
		if ( ! self::is_slug( $slug ) ) {
			return new WP_Error( 'fleetpress_invalid_slug', __( 'That is not a valid plugin or theme name.', 'fleetpress-connector' ), array( 'status' => 400 ) );
		}
		if ( 'theme' === $kind ) {
			// get_theme_root() needs theme.php, which is loaded before must-use plugins.
			return array( untrailingslashit( get_theme_root() ), $slug, false );
		}
		if ( 'plugin' === $kind ) {
			// A plugin is usually a folder; a few (like Hello Dolly) are a single file.
			$single = ! is_dir( WP_PLUGIN_DIR . '/' . $slug ) && is_file( WP_PLUGIN_DIR . '/' . $slug . '.php' );
			return array( WP_PLUGIN_DIR, $single ? $slug . '.php' : $slug, $single );
		}
		return new WP_Error( 'fleetpress_invalid_kind', __( 'FleetPress cannot back that up.', 'fleetpress-connector' ), array( 'status' => 400 ) );
	}

	/**
	 * Adds a folder to a zip archive, with paths relative to its parent.
	 *
	 * @param ZipArchive $zip    Archive.
	 * @param string     $parent Parent folder.
	 * @param string     $name   Folder or file name inside the parent.
	 */
	private static function add_to_zip( ZipArchive $zip, $parent, $name ) {
		$full = $parent . '/' . $name;
		if ( is_file( $full ) ) {
			$zip->addFile( $full, $name );
			return;
		}
		$zip->addEmptyDir( $name );
		$items = new RecursiveIteratorIterator( new RecursiveDirectoryIterator( $full, FilesystemIterator::SKIP_DOTS ), RecursiveIteratorIterator::SELF_FIRST );
		foreach ( $items as $item ) {
			$relative = $name . '/' . str_replace( '\\', '/', substr( $item->getPathname(), strlen( $full ) + 1 ) );
			if ( $item->isDir() ) {
				$zip->addEmptyDir( $relative );
			} elseif ( $item->isFile() ) {
				$zip->addFile( $item->getPathname(), $relative );
			}
		}
	}

	/**
	 * Backs up a plugin, a theme or the languages folder.
	 *
	 * @param string      $kind    plugin, theme or languages.
	 * @param string      $slug    Slug for plugins and themes.
	 * @param string|null $version The version being backed up, if known.
	 * @return array|WP_Error The backup's description.
	 */
	public static function create( $kind, $slug, $version = null ) {
		$failed = new WP_Error( 'fleetpress_backup_failed', __( 'The site could not make a backup, so nothing was changed.', 'fleetpress-connector' ), array( 'status' => 500 ) );
		if ( ! class_exists( 'ZipArchive' ) ) {
			$failed->add_data(
				array(
					'status' => 500,
					'detail' => 'The PHP zip extension (ZipArchive) is not available.',
				)
			);
			return $failed;
		}
		$where = self::locate( $kind, $slug );
		$dir   = self::dir();
		if ( is_wp_error( $where ) ) {
			return $where;
		}
		if ( is_wp_error( $dir ) ) {
			return $dir;
		}
		list( $parent, $name ) = $where;
		if ( ! file_exists( $parent . '/' . $name ) ) {
			return new WP_Error( 'fleetpress_not_found', __( 'That plugin or theme is not installed on this site.', 'fleetpress-connector' ), array( 'status' => 404 ) );
		}

		$file = self::make_name( $kind, ( 'languages' === $kind ) ? '' : $slug, $version );
		$zip  = new ZipArchive();
		if ( true !== $zip->open( $dir . $file, ZipArchive::CREATE | ZipArchive::EXCL ) ) {
			return $failed;
		}
		self::add_to_zip( $zip, $parent, $name );
		if ( ! $zip->close() || ! is_file( $dir . $file ) ) {
			// phpcs:ignore WordPress.PHP.NoSilencedErrors.Discouraged, WordPress.WP.AlternativeFunctions.unlink_unlink -- Cleaning up a partial archive.
			@unlink( $dir . $file );
			return $failed;
		}
		self::prune( $kind, ( 'languages' === $kind ) ? '' : $slug );
		return self::describe( $file );
	}

	/**
	 * Deletes a folder and everything in it.
	 *
	 * @param string $path Folder or file.
	 */
	public static function remove_tree( $path ) {
		// phpcs:disable WordPress.PHP.NoSilencedErrors.Discouraged, WordPress.WP.AlternativeFunctions -- Runs before WP_Filesystem is available (rescue).
		if ( is_link( $path ) || is_file( $path ) ) {
			@unlink( $path );
			return;
		}
		if ( ! is_dir( $path ) ) {
			return;
		}
		$items = new RecursiveIteratorIterator( new RecursiveDirectoryIterator( $path, FilesystemIterator::SKIP_DOTS ), RecursiveIteratorIterator::CHILD_FIRST );
		foreach ( $items as $item ) {
			if ( $item->isDir() && ! $item->isLink() ) {
				@rmdir( $item->getPathname() );
			} else {
				@unlink( $item->getPathname() );
			}
		}
		@rmdir( $path );
		// phpcs:enable
	}

	/**
	 * Puts a backup back.
	 *
	 * The archive is unpacked next to the live folder first. Only when that worked is the
	 * live folder moved aside and the restored one moved in, so a damaged backup can never
	 * leave the site without the plugin.
	 *
	 * @param mixed $backup_id Backup file name.
	 * @return true|WP_Error
	 */
	public static function restore( $backup_id ) {
		$path = self::path( $backup_id );
		if ( is_wp_error( $path ) ) {
			return $path;
		}
		$parts  = self::parse_name( $backup_id );
		$failed = new WP_Error( 'fleetpress_restore_failed', __( 'The site could not put the backup back.', 'fleetpress-connector' ), array( 'status' => 500 ) );
		if ( 'db' === $parts['kind'] || ! class_exists( 'ZipArchive' ) ) {
			return $failed;
		}
		$where = self::locate( $parts['kind'], $parts['target'] );
		if ( is_wp_error( $where ) ) {
			return $where;
		}
		$parent = $where[0];
		$zip    = new ZipArchive();
		if ( true !== $zip->open( $path ) ) {
			return $failed;
		}
		// The archive holds exactly one top-level entry: the folder (or single file) that was backed up.
		$top  = strtok( (string) $zip->getNameIndex( 0 ), '/' );
		$safe = ( 'languages' === $parts['kind'] ) ? ( basename( WP_LANG_DIR ) === $top ) : ( $parts['target'] === $top || $parts['target'] . '.php' === $top );
		for ( $i = 0; $safe && $i < $zip->numFiles; $i++ ) {
			$entry = (string) $zip->getNameIndex( $i );
			$safe  = ( 0 === strpos( $entry, $top ) ) && false === strpos( $entry, '..' );
		}
		if ( ! $safe ) {
			$zip->close();
			return $failed;
		}

		$token   = bin2hex( random_bytes( 4 ) );
		$staging = $parent . '/.fleetpress-restore-' . $token;
		$old     = $parent . '/.fleetpress-old-' . $token;
		$live    = $parent . '/' . $top;
		// phpcs:disable WordPress.PHP.NoSilencedErrors.Discouraged, WordPress.WP.AlternativeFunctions -- Runs before WP_Filesystem is available (rescue).
		$unpacked = @mkdir( $staging ) && $zip->extractTo( $staging );
		$zip->close();
		if ( ! $unpacked || ! file_exists( $staging . '/' . $top ) ) {
			self::remove_tree( $staging );
			return $failed;
		}
		if ( file_exists( $live ) && ! @rename( $live, $old ) ) {
			self::remove_tree( $staging );
			return $failed;
		}
		if ( ! @rename( $staging . '/' . $top, $live ) ) {
			// Put the live folder back exactly as it was.
			if ( file_exists( $old ) ) {
				@rename( $old, $live );
			}
			self::remove_tree( $staging );
			return $failed;
		}
		// phpcs:enable
		self::remove_tree( $staging );
		self::remove_tree( $old );
		if ( function_exists( 'wp_opcache_invalidate_directory' ) && is_dir( $live ) ) {
			wp_opcache_invalidate_directory( $live );
		} elseif ( function_exists( 'opcache_reset' ) ) {
			// phpcs:ignore WordPress.PHP.NoSilencedErrors.Discouraged -- May be disabled by the host.
			@opcache_reset();
		}
		return true;
	}

	/**
	 * The backups that exist, newest first.
	 *
	 * @return array[]
	 */
	public static function all() {
		$dir = self::dir();
		if ( is_wp_error( $dir ) ) {
			return array();
		}
		$names = array();
		foreach ( (array) scandir( $dir ) as $name ) {
			if ( null !== self::parse_name( $name ) ) {
				$names[] = $name;
			}
		}
		// The timestamp is the last part of the name.
		usort(
			$names,
			static function ( $a, $b ) {
				return strcmp( substr( strrchr( $b, '@' ), 1 ), substr( strrchr( $a, '@' ), 1 ) );
			}
		);
		return array_map( array( __CLASS__, 'describe' ), $names );
	}

	/**
	 * Deletes one backup.
	 *
	 * @param mixed $backup_id Backup file name.
	 * @return true|WP_Error
	 */
	public static function delete( $backup_id ) {
		$path = self::path( $backup_id );
		if ( is_wp_error( $path ) ) {
			return $path;
		}
		// phpcs:ignore WordPress.WP.AlternativeFunctions.unlink_unlink -- A file this class created, in its own folder.
		unlink( $path );
		return true;
	}

	/**
	 * Keeps only the newest backups of one thing.
	 *
	 * @param string $kind   Kind.
	 * @param string $target Slug, or empty.
	 */
	public static function prune( $kind, $target ) {
		$kept = 0;
		foreach ( self::all() as $backup ) {
			if ( $backup['kind'] === $kind && $backup['target'] === $target ) {
				++$kept;
				if ( $kept > self::KEEP ) {
					self::delete( $backup['location'] );
				}
			}
		}
	}

	/**
	 * Removes every backup and the backups folder. Used on uninstall.
	 */
	public static function delete_everything() {
		self::remove_tree( WP_CONTENT_DIR . '/fleetpress-backups' );
	}
}
