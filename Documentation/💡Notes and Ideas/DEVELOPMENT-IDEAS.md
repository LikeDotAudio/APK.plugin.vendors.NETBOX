# Development ideas in PLUGIN.NETBOX

← [Notes and Ideas](INDEX.md) · [Wiki home](../README.md) · [Repo README](../../README.md)

These are directions that the code and its history show. This page holds no to-do list. Roadmap items live only in the monorepo `roadmap.htm`.

## Discovery becomes inventory

Devices that the bench hears can fill NetBox without typing. The write is a separate binary with its own key and its own profile.

## The model is a second source

`--from-model` writes the planned site, from IFC, into NetBox. The row is found by the IfcGlobalId, so a rename moves the row and makes no second one (ROAD-3598). NetBox never writes back to the model.

## Ask for only what displays draw

The eight collections are a closed set. NetBox has more than two hundred list routes; the code takes the ones about place, thing and connection.

*Part of APK.audio. MIT Licence.*
