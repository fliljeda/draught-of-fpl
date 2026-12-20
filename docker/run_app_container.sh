#!/usr/bin/env bash

function cleanup {
    docker container stop dof >/dev/null 2>&1 || true
    docker container rm dof >/dev/null 2>&1 || true
}
trap cleanup INT EXIT TERM

# Finished gameweeks are saved in the dof-cache volume, so the next run reads them from there
 docker run --init --rm -p 8000:80 --env DOF_LEAGUE_ID=26952 --volume dof-cache:/app/cache --name dof dof
