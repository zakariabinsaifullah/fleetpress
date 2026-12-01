<?php
/**
 * File reading and writing for the FleetPress app's AI features, and SEO fields.
 *
 * File access is OFF until an administrator switches it on (Tools → FleetPress), and is
 * also off when the site defines DISALLOW_FILE_EDIT. Only files inside the WordPress
 * folder are reachable; secrets (wp-config.php, .env, keys) and FleetPress's own files
 * never are. Only existing files can be changed, and PHP must pass a syntax check first.
 *
 * @package FleetPress_Connector
 */

defined( 'ABSPATH' ) || exit;

/**
 * Files and SEO fields.
 */
class FleetPress_Files {

	const MAX_BYTES = 1048576;

	const DENIED_NAMES      = array( 'wp-config.php', 'wp-config-sample.php', '.htpasswd', 'fleetpress-rescue.php', 'auth.json', 'id_rsa' );
	const DENIED_PREFIXES   = array( '.env', 'id_ed25519', 'id_ecdsa' );
	const DENIED_EXTENSIONS = array( 'key', 'pem', 'p12', 'pfx', 'sql', 'gz', 'zip' );
	const DENIED_FOLDERS    = array( '.git', '.ssh', 'fleetpress-backups', '.fleetpress', 'fleetpress-connector' );
	const EDITABLE          = array( 'php', 'css', 'js', 'html', 'txt', 'json' );

	/**
	 * Whether file access is switched on.
	 *
	 * @return bool
	 */
	public static function enabled() {
		return (bool) get_option( FleetPress_Store::OPTION_FILE_ACCESS ) && ! ( defined( 'DISALLOW_FILE_EDIT' ) && DISALLOW_FILE_EDIT );
	}

	/**
	 * The error for when file access is off.
	 *
	 * @return WP_Error
	 */
	private static function off() {
		return new WP_Error(
			'fleetpress_file_access_off',
			__( 'File access is switched off on this site. An administrator can switch it on under Tools → FleetPress.', 'fleetpress-connector' ),
			array( 'status' => 403 )
		);
	}

	/**
	 * The error for a path that may not be used.
	 *
	 * @return WP_Error
	 */
	private static function refused() {
		return new WP_Error( 'fleetpress_path_refused', __( 'That file cannot be used.', 'fleetpress-connector' ), array( 'status' => 403 ) );
	}

	/**
	 * Checks a path relative to the WordPress folder against the same rules as the app.
	 *
	 * @param string $path Relative path.
	 * @return string|null The normalised path, or null if refused.
	 */
	public static function check_path( $path ) {
		$path = trim( (string) $path );
		if ( '' === $path || strlen( $path ) > 512 || preg_match( '/[\x00-\x1f\\\\:]/', $path ) || in_array( $path[0], array( '/', '~', '-' ), true ) ) {
			return null;
		}
		$parts = array();
		foreach ( explode( '/', $path ) as $part ) {
			if ( '' === $part || '.' === $part ) {
				continue;
			}
			if ( '..' === $part ) {
				return null;
			}
			$parts[] = $part;
		}
		if ( ! $parts ) {
			return null;
		}
		$original = (string) array_pop( $parts );
		$name     = strtolower( $original );
		foreach ( $parts as $folder ) {
			if ( in_array( strtolower( $folder ), self::DENIED_FOLDERS, true ) ) {
				return null;
			}
		}
		if ( in_array( $name, self::DENIED_NAMES, true ) ) {
			return null;
		}
		foreach ( self::DENIED_PREFIXES as $prefix ) {
			if ( 0 === strpos( $name, $prefix ) ) {
				return null;
			}
		}
		if ( in_array( self::extension( $name ), self::DENIED_EXTENSIONS, true ) ) {
			return null;
		}
		$parts[] = $original;
		return implode( '/', $parts );
	}

	/**
	 * A file name's lower-case extension.
	 *
	 * @param string $name File name.
	 * @return string
	 */
	private static function extension( $name ) {
		$dot = strrpos( $name, '.' );
		return ( false === $dot || 0 === $dot ) ? '' : strtolower( substr( $name, $dot + 1 ) );
	}

	/**
	 * The real path of an existing file, if it is inside the WordPress folder (symlinks followed).
	 *
	 * @param string $relative Checked relative path.
	 * @return string|null
	 */
	private static function real_file( $relative ) {
		$root = realpath( ABSPATH );
		$file = realpath( ABSPATH . $relative );
		if ( false === $root || false === $file || ! is_file( $file ) ) {
			return null;
		}
		return self::inside_root( $root, $file ) ? $file : null;
	}

	/**
	 * Whether a real path is inside the real root folder.
	 *
	 * @param string $root     Real root, without a trailing slash.
	 * @param string $resolved Real path.
	 * @return bool
	 */
	public static function inside_root( $root, $resolved ) {
		$root = rtrim( $root, '/' );
		return '' !== $root && 0 === strpos( $resolved, $root . '/' ) && false === strpos( $resolved, '/../' );
	}

	/**
	 * Whether PHP code parses. Uses PHP's own parser, without running the code.
	 *
	 * @param string $code PHP source.
	 * @return true|string True, or the parse error message.
	 */
	public static function php_syntax( $code ) {
		try {
			token_get_all( $code, TOKEN_PARSE );
			return true;
		} catch ( ParseError $error ) {
			return $error->getMessage() . ' (line ' . $error->getLine() . ')';
		}
	}

	/**
	 * Reads a file.
	 *
	 * @param string $path Relative path.
	 * @return array|WP_Error array( path, content, size, sha256 )
	 */
	public static function read( $path ) {
		if ( ! self::enabled() ) {
			return self::off();
		}
		$relative = self::check_path( $path );
		$file     = null === $relative ? null : self::real_file( $relative );
		if ( null === $file ) {
			return self::refused();
		}
		$size = (int) filesize( $file );
		if ( $size > self::MAX_BYTES ) {
			return new WP_Error( 'fleetpress_file_too_large', __( 'That file is too large to read.', 'fleetpress-connector' ), array( 'status' => 413 ) );
		}
		// phpcs:ignore WordPress.WP.AlternativeFunctions.file_get_contents_file_get_contents -- A local file, checked above.
		$content = (string) file_get_contents( $file );
		return array(
			'path'    => $relative,
			'content' => $content,
			'size'    => strlen( $content ),
			'sha256'  => hash( 'sha256', $content ),
		);
	}

	/**
	 * Replaces an existing file's content. Refuses if the file changed since it was read.
	 *
	 * @param string $path     Relative path.
	 * @param string $content  New content.
	 * @param string $expected sha256 of the content the app read and backed up.
	 * @return array|WP_Error array( path, size, sha256 )
	 */
	public static function write( $path, $content, $expected ) {
		if ( ! self::enabled() ) {
			return self::off();
		}
		$relative = self::check_path( $path );
		$file     = null === $relative ? null : self::real_file( $relative );
		if ( null === $file || ! in_array( self::extension( $relative ), self::EDITABLE, true ) || ! is_string( $content ) ) {
			return self::refused();
		}
		if ( strlen( $content ) > self::MAX_BYTES ) {
			return new WP_Error( 'fleetpress_file_too_large', __( 'That file is too large to save.', 'fleetpress-connector' ), array( 'status' => 413 ) );
		}
		// phpcs:ignore WordPress.WP.AlternativeFunctions.file_get_contents_file_get_contents -- A local file, checked above.
		$current = (string) file_get_contents( $file );
		if ( ! hash_equals( hash( 'sha256', $current ), (string) $expected ) ) {
			return new WP_Error( 'fleetpress_file_changed', __( 'The file changed since it was read, so it was not saved.', 'fleetpress-connector' ), array( 'status' => 409 ) );
		}
		if ( 'php' === self::extension( $relative ) ) {
			$syntax = self::php_syntax( $content );
			if ( true !== $syntax ) {
				return new WP_Error( 'fleetpress_php_invalid', __( 'The new PHP code has a syntax error, so it was not saved.', 'fleetpress-connector' ), array( 'status' => 422, 'detail' => $syntax ) );
			}
		}
		// Write next to the file and rename, so a half-written file is never live.
		$temp = dirname( $file ) . '/.fleetpress-' . wp_generate_password( 12, false ) . '.tmp';
		// phpcs:disable WordPress.WP.AlternativeFunctions -- Atomic replace of one local file.
		if ( false === file_put_contents( $temp, $content ) ) {
			return new WP_Error( 'fleetpress_failed', __( 'The site could not save the file.', 'fleetpress-connector' ), array( 'status' => 500 ) );
		}
		$perms = fileperms( $file );
		if ( false !== $perms ) {
			chmod( $temp, $perms & 0777 );
		}
		if ( ! rename( $temp, $file ) ) {
			@unlink( $temp ); // phpcs:ignore WordPress.PHP.NoSilencedErrors.Discouraged
			return new WP_Error( 'fleetpress_failed', __( 'The site could not save the file.', 'fleetpress-connector' ), array( 'status' => 500 ) );
		}
		// phpcs:enable
		if ( function_exists( 'opcache_invalidate' ) ) {
			opcache_invalidate( $file, true );
		}
		/* translators: %s: file path */
		FleetPress_Log::add( 'file_write', sprintf( __( 'The app changed %s', 'fleetpress-connector' ), $relative ) );
		return array(
			'path'   => $relative,
			'size'   => strlen( $content ),
			'sha256' => hash( 'sha256', $content ),
		);
	}

	/**
	 * The SEO plugin in use and the meta keys it keeps a post's title and description in.
	 *
	 * @return array|null array( plugin, title, description ) or null without a known SEO plugin.
	 */
	public static function seo_keys() {
		if ( defined( 'WPSEO_VERSION' ) ) {
			return array(
				'plugin'      => 'yoast',
				'title'       => '_yoast_wpseo_title',
				'description' => '_yoast_wpseo_metadesc',
			);
		}
		if ( defined( 'RANK_MATH_VERSION' ) ) {
			return array(
				'plugin'      => 'rankmath',
				'title'       => 'rank_math_title',
				'description' => 'rank_math_description',
			);
		}
		return null;
	}

	/**
	 * A post's SEO title and description as the SEO plugin stores them.
	 *
	 * @param int $post_id Post ID.
	 * @return array|WP_Error
	 */
	public static function seo_read( $post_id ) {
		$keys = self::seo_keys();
		$post = get_post( (int) $post_id );
		if ( null === $keys ) {
			return new WP_Error( 'fleetpress_no_seo_plugin', __( 'No supported SEO plugin (Yoast SEO or Rank Math) is active.', 'fleetpress-connector' ), array( 'status' => 409 ) );
		}
		if ( ! $post || ! current_user_can( 'edit_post', $post->ID ) ) {
			return new WP_Error( 'fleetpress_not_found', __( 'That post was not found.', 'fleetpress-connector' ), array( 'status' => 404 ) );
		}
		return array(
			'post_id'     => $post->ID,
			'plugin'      => $keys['plugin'],
			'url'         => (string) get_permalink( $post ),
			'post_title'  => get_the_title( $post ),
			'title'       => (string) get_post_meta( $post->ID, $keys['title'], true ),
			'description' => (string) get_post_meta( $post->ID, $keys['description'], true ),
		);
	}

	/**
	 * Sets one SEO field of a post.
	 *
	 * @param int    $post_id Post ID.
	 * @param string $field   title or description.
	 * @param string $value   New value.
	 * @return array|WP_Error The fields after the change.
	 */
	public static function seo_write( $post_id, $field, $value ) {
		$before = self::seo_read( $post_id );
		if ( is_wp_error( $before ) ) {
			return $before;
		}
		if ( ! in_array( $field, array( 'title', 'description' ), true ) || ! is_string( $value ) || strlen( $value ) > 1000 ) {
			return new WP_Error( 'fleetpress_invalid', __( 'That SEO change is not valid.', 'fleetpress-connector' ), array( 'status' => 400 ) );
		}
		$keys = self::seo_keys();
		update_post_meta( (int) $post_id, $keys[ $field ], sanitize_text_field( $value ) );
		/* translators: 1: field, 2: post ID */
		FleetPress_Log::add( 'seo_write', sprintf( __( 'The app changed the SEO %1$s of post %2$d', 'fleetpress-connector' ), $field, (int) $post_id ) );
		return self::seo_read( $post_id );
	}
}
