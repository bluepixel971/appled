import type { Metadata } from "next";
import Link from "next/link";
import type { ReactNode } from "react";
import { longDate, POSTS } from "../lib/blog";

function find(slug: string) {
  const post = POSTS.find((post) => post.slug === slug);
  if (!post) throw new Error(`no post ${slug} in lib/blog.ts`);
  return post;
}

export function postMetadata(slug: string): Metadata {
  const { title, summary } = find(slug);
  return { title, description: summary };
}

export function Post({ slug, children }: { slug: string; children: ReactNode }) {
  const post = find(slug);
  return (
    <main className="post wrap">
      <article>
        <h1>{post.title}</h1>
        <p className="date">
          <time dateTime={post.date}>{longDate(post.date)}</time>
        </p>
        {children}
      </article>
      <p className="back">
        <Link href="/blog">All posts</Link>
      </p>
    </main>
  );
}
