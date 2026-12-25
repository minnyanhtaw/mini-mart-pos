#!/bin/sh
set -e

if [ "$1" = "apache2-foreground" ]; then
    mkdir -p storage/framework/cache/data storage/framework/sessions storage/framework/views storage/logs storage/app/public storage/app/private
    chown -R www-data:www-data storage bootstrap/cache
    exec apache2-foreground
fi

exec "$@"