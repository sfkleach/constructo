# Task: Lesson 05 - Adopting Types

**Note to author: this lesson demonstrates the adoption of a Rust type
to model a Constructo enum. Adopting to model a basic type is covered
in lesson 05a.**

## Overview

Although Constructo provides some useful built-in types and the code-generator
can write new, intuitive enums, sometimes you want to use the types from other
libraries. 

As an example, we might be modelling the contents of a simplified `/etc/hosts`
file, which specifies a list of IP-addresses and domain names. We might write:

```
enum Hosts = Hosts[HostEntry];
enum HostEntry = HostEntry { ipaddr: IPAddress, domain: String };
enum IPAddress = IPAddress(String);
```

However Rust aleady has a perfectly good datatype for representing IP addresses
in `core::net`.

```rs
enum IpAddr { V4(Ipv4Addr), V6(Ipv6Addr) }
```

It would be nice if `IPAddress("127.0.0.1")` was read in as an IpAddr without
us doing extra work. We call this type-adoption, where we arrange for the code
generator to use an existing Rust type instead of generating its own version.
