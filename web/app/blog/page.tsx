import type { Metadata } from "next";
import Link from "next/link";
import { longDate, POSTS } from "../../lib/blog";

export const metadata: Metadata = {
  title: "Blog",
  description: "News about appled and how it works.",
};

export default function Blog() {
  return (
    <main className="post wrap">
      <h1>Blog</h1>
      <ul className="posts">
        {POSTS.map((post) => (
          <li key={post.slug}>
            <h2>
              <Link href={`/blog/${post.slug}`}>{post.title}</Link>
            </h2>
            <p>{post.summary}</p>
            <p className="date">
              <time dateTime={post.date}>{longDate(post.date)}</time>
            </p>
          </li>
        ))}
      </ul>
    </main>
  );
}
